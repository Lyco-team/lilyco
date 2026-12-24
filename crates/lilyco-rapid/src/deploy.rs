use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use crate::{
    NewProject, Preset, Result,
    database::{Database, Driver},
    frontend,
    run::checked,
    scaffold::{SKELETON, extract, put},
};

macro_rules! write_worker {
    ($dir:expr, $($name:literal),+ $(,)?) => {
        $(put($dir, $name, include_bytes!(concat!("../ops/worker/", $name)))?;)+
    };
}

#[derive(clap::Args)]
pub struct Options {
    #[arg(long, value_enum, default_value = "cloudflare")]
    target: Target,
    #[arg(long, default_value = ".")]
    dir: PathBuf,
    /// Apply local migrations and start an isolated development worker.
    #[arg(long, conflicts_with = "publish")]
    local: bool,
    /// Publish the production entry point using the project's Wrangler configuration.
    #[arg(long)]
    publish: bool,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum Target {
    Cloudflare,
}

pub fn generate(path: &Path, project: &NewProject) -> Result<()> {
    if !matches!(project.preset, Preset::Fullstack)
        || project.auth
        || project.gateway.is_some()
        || project.db != Database::Sqlite
        || project.db_driver != Driver::Auto
    {
        return Err("--serverless uses fullstack, D1 and Access; omit --auth, --gateway and native database options".into());
    }
    let worker = path.join("worker");
    write_worker!(
        &worker,
        "access.mjs",
        "access.test.mjs",
        "index.mjs",
        "build.mjs",
        "local.mjs",
        "runtime.mjs",
        "openapi.mjs",
        "package.json",
        "package-lock.json",
        "src/lib.rs",
        "migrations/0001_records.sql"
    );
    let config = include_str!("../ops/worker/wrangler.json").replace("PROJECT_NAME", &project.name);
    put(&worker, "wrangler.json", config.as_bytes())?;
    put(
        &worker,
        "Cargo.toml",
        include_bytes!("../ops/worker/Cargo.toml.tmpl"),
    )?;
    let core = SKELETON.get_dir("core").ok_or("missing core template")?;
    fs::create_dir(path.join("core"))?;
    extract(core, path)?;
    fs::rename(
        path.join("core/Cargo.toml.tmpl"),
        path.join("core/Cargo.toml"),
    )?;
    put(
        path,
        "Cargo.toml",
        include_bytes!("../ops/worker/workspace.toml.tmpl"),
    )?;
    put(
        path,
        "Rapid.toml",
        include_str!("../ops/worker/Rapid.toml")
            .replace("Lilyco Rapid", &project.name)
            .as_bytes(),
    )?;
    put(path, ".gitignore", include_bytes!("../.gitignore"))?;
    put(path, "LICENSE", include_bytes!("../templates/LICENSE"))?;
    put(path, "README.md", include_bytes!("../ops/SERVERLESS.md"))?;
    frontend::write(&path.join("web"), project.frontend, true)?;
    put(
        path,
        "web/src/sso.ts",
        b"export const sso = true;\nexport const access = true;\n",
    )
}

pub fn local(dir: PathBuf) -> Result<()> {
    run(Options {
        dir,
        local: true,
        publish: false,
        target: Target::Cloudflare,
    })
}

pub fn run(options: Options) -> Result<()> {
    let Target::Cloudflare = options.target;
    let root = options.dir.canonicalize()?;
    if root.join("src/lib.rs").is_file()
        && root.join("build.mjs").is_file()
        && root.join("../Rapid.toml").is_file()
    {
        return Err("run deploy from the Rapid project root, one level above worker/".into());
    }
    let worker = root.join("worker");
    if !worker.join("wrangler.json").is_file() {
        // Existing sites maintain their own asset preparation and routing policy.
        if !root.join("wrangler.json").is_file() {
            return Err("expected a --serverless project or an existing Wrangler site".into());
        }
        return wrangler(&root, &options);
    }
    let web = root.join("web");
    let mut install = Command::new("pnpm");
    install
        .current_dir(&web)
        .args(["install", "--prefer-offline"]);
    if web.join("pnpm-lock.yaml").is_file() {
        install.arg("--frozen-lockfile");
    }
    checked(&mut install)?;
    checked(Command::new("pnpm").current_dir(web).arg("build"))?;
    checked(Command::new("npm").current_dir(&worker).args([
        "ci",
        "--ignore-scripts",
        "--no-audit",
        "--no-fund",
        "--prefer-offline",
    ]))?;
    let mut cargo = Command::new("cargo");
    cargo.current_dir(&root).args([
        "build",
        "--release",
        "--target",
        "wasm32-unknown-unknown",
        "--target-dir",
        "target",
        "-p",
        "rapid-worker",
    ]);
    if root.join("Cargo.lock").is_file() {
        cargo.arg("--locked");
    }
    checked(&mut cargo)?;
    checked(Command::new("wasm-bindgen").current_dir(&worker).args([
        "--target",
        "web",
        "--out-dir",
        "pkg",
        "../target/wasm32-unknown-unknown/release/rapid_worker.wasm",
    ]))?;
    checked(
        Command::new("node")
            .current_dir(&worker)
            .arg("build.mjs")
            .arg(if options.publish { "publish" } else { "build" }),
    )?;
    wrangler(&worker, &options)
}

fn wrangler(dir: &Path, options: &Options) -> Result<()> {
    let command = || {
        let local = dir.join("node_modules/wrangler/bin/wrangler.js");
        let mut command = if local.is_file() {
            let mut node = Command::new("node");
            node.arg(local);
            node
        } else {
            Command::new("wrangler")
        };
        command.current_dir(dir);
        command
    };
    if options.local {
        let mut dev = command();
        dev.args(["dev", "--local", "--ip", "127.0.0.1"]);
        if dir.join("wrangler.local.json").is_file() && dir.join("src/lib.rs").is_file() {
            checked(command().args([
                "d1",
                "migrations",
                "apply",
                "DB",
                "--local",
                "--config",
                "wrangler.local.json",
            ]))?;
            dev.args(["--config", "wrangler.local.json"]);
        }
        checked(&mut dev)
    } else {
        let mut deploy = command();
        deploy.arg("deploy");
        if !options.publish {
            deploy.arg("--dry-run");
        }
        checked(&mut deploy)
    }
}
