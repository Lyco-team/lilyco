use std::{
    fs,
    path::{Path, PathBuf},
};

use include_dir::{Dir, include_dir};

use crate::{Gateway, NewProject, Preset, Result, database::StorageChoice, frontend, slug};

pub(super) const SKELETON: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/templates/skeleton");
const WORKSPACE: &str = include_str!("../templates/workspace-Cargo.toml");

macro_rules! contents {
    ($path:literal) => {
        include_bytes!(concat!("../", $path))
    };
}

pub fn new(project: &NewProject) -> Result<PathBuf> {
    let name = &project.name;
    let storage = StorageChoice {
        database: project.db,
        driver: project.db_driver,
    };
    storage.check()?;
    let gateway = gateway(project)?;
    frontend::validate(
        project.frontend,
        matches!(project.preset, Preset::Fullstack),
    )?;
    if !slug(name) {
        return Err(
            "project name must be lowercase, with up to 48 letters, digits or hyphens".into(),
        );
    }
    let path = project.dir.join(name);
    create(&path, || populate(&path, project, storage, gateway))?;
    Ok(path)
}

pub fn preview_frontend(project: &Path, options: frontend::Options) -> Result<PathBuf> {
    if !project.join("Rapid.toml").is_file() {
        return Err("project directory must contain Rapid.toml".into());
    }
    frontend::validate(options, true)?;
    let path = project.join("web-next");
    if project.join("worker/wrangler.json").is_file() {
        return Err("Worker projects bundle web/ directly; select --ui at project creation".into());
    }
    let sso = project.join("Cargo.toml").is_file()
        && fs::read_to_string(project.join("Cargo.toml"))?.contains("features = [\"sso\"]");
    create(&path, || frontend::write(&path, options, sso))?;
    Ok(path)
}

fn create(path: &Path, populate: impl FnOnce() -> Result<()>) -> Result<()> {
    fs::create_dir(path).map_err(|error| format!("create {}: {error}", path.display()))?;
    if let Err(error) = populate() {
        if let Err(cleanup) = fs::remove_dir_all(path) {
            eprintln!(
                "could not remove incomplete directory {}: {cleanup}",
                path.display()
            );
        }
        return Err(error);
    }
    Ok(())
}

fn populate(
    path: &Path,
    project: &NewProject,
    storage: StorageChoice,
    gateway: Gateway,
) -> Result<()> {
    if project.serverless {
        return crate::deploy::generate(path, project);
    }
    let workspace = if project.sso {
        WORKSPACE
            .replace("0.1.8", "0.1.11")
            .replace("features = []", "features = [\"sso\"]")
    } else if project.auth {
        WORKSPACE.replace("features = []", "features = [\"auth\"]")
    } else {
        WORKSPACE.to_owned()
    };
    put(path, "Cargo.toml", workspace.as_bytes())?;
    let settings = include_str!("../Rapid.toml").replace("Lilyco Rapid", &project.name);
    put(path, "Rapid.toml", storage.config(&settings).as_bytes())?;
    put(path, ".gitignore", contents!(".gitignore"))?;
    put(path, ".dockerignore", contents!(".dockerignore"))?;
    put(path, "LICENSE", include_bytes!("../templates/LICENSE"))?;
    put(path, "README.md", contents!("ops/PROJECT.md"))?;
    put(path, "ops/Dockerfile.api", contents!("ops/Dockerfile.api"))?;
    extract(&SKELETON, path)?;
    if project.sso {
        put(path, "server/src/lib.rs", contents!("templates/lib.sso.rs"))?;
        fs::remove_file(path.join("server/src/lib.auth.rs"))?;
        fs::remove_file(path.join("server/migrations/auth.sql"))?;
    }
    if project.auth {
        put(
            path,
            "server/src/lib.rs",
            include_bytes!("../templates/skeleton/server/src/lib.auth.rs"),
        )?;
        put(
            path,
            "server/migrations/auth.sql",
            include_bytes!("../templates/skeleton/server/migrations/auth.sql"),
        )?;
    }
    fs::rename(
        path.join("core/Cargo.toml.tmpl"),
        path.join("core/Cargo.toml"),
    )?;
    fs::rename(
        path.join("server/Cargo.toml.tmpl"),
        path.join("server/Cargo.toml"),
    )?;
    storage.write(path)?;

    match (project.preset, gateway) {
        (Preset::Api, Gateway::Direct) => {
            put(path, "compose.yaml", contents!("ops/compose.api.yml"))
        }
        (Preset::Api, Gateway::Caddy | Gateway::Pingap) => write_api_gateway(path, gateway),
        (Preset::Fullstack, Gateway::Caddy | Gateway::Pingap) => write_web(path, gateway, project),
        _ => Err("invalid gateway for project preset".into()),
    }?;
    if project.sso {
        let compose = fs::read_to_string(path.join("compose.yaml"))?.replacen(
            "  api:\n",
            "  api:\n    environment:\n      RAPID_PUBLIC_ORIGIN:\n      RAPID_SSO_MODE:\n      RAPID_AUTH_POLICY:\n      RAPID_AUTH_ROLES:\n      RAPID_OIDC_ISSUER:\n      RAPID_OIDC_CLIENT_ID:\n      RAPID_OIDC_CLIENT_SECRET:\n      RAPID_OIDC_SUBJECTS:\n      RAPID_SESSION_SECRET:\n      RAPID_SESSION_TTL_SECS:\n      RAPID_SYNC_TTL_SECS:\n      RAPID_SYNC_WEBHOOK_SECRET:\n      RAPID_ACCOUNT_SYNC_DB:\n      RAPID_LILYCO_ACCOUNT_ORIGIN:\n      RAPID_LILYCO_SESSION_SECRET:\n",
            1,
        );
        put(path, "compose.yaml", compose.as_bytes())?;
    }
    Ok(())
}

fn gateway(project: &NewProject) -> Result<Gateway> {
    match (project.preset, project.gateway) {
        (Preset::Api, None | Some(Gateway::Direct)) => Ok(Gateway::Direct),
        (Preset::Fullstack, None) | (_, Some(Gateway::Caddy)) => Ok(Gateway::Caddy),
        (_, Some(Gateway::Pingap)) => Ok(Gateway::Pingap),
        (Preset::Fullstack, Some(Gateway::Direct)) => {
            Err("fullstack requires Caddy or Pingap to serve the web build".into())
        }
    }
}

fn write_api_gateway(path: &Path, gateway: Gateway) -> Result<()> {
    let recipe = match gateway {
        Gateway::Caddy => {
            put(path, "ops/Caddyfile", contents!("ops/caddy-api.Caddyfile"))?;
            contents!("ops/compose.api-caddy.yml").as_slice()
        }
        Gateway::Pingap => {
            put(path, "ops/Pingap.toml", contents!("ops/pingap-api.toml"))?;
            contents!("ops/compose.api-pingap.yml").as_slice()
        }
        Gateway::Direct => return Err("a proxy gateway is required".into()),
    };
    put(path, "compose.yaml", recipe)
}

fn write_web(path: &Path, gateway: Gateway, project: &NewProject) -> Result<()> {
    put(path, "compose.yaml", contents!("ops/compose.fullstack.yml"))?;
    let runtime = match gateway {
        Gateway::Caddy => {
            put(path, "ops/Caddyfile", contents!("ops/Caddyfile"))?;
            include_str!("../ops/caddy-runtime.Dockerfile")
        }
        Gateway::Pingap => {
            put(path, "ops/Pingap.toml", contents!("ops/pingap-web.toml"))?;
            include_str!("../ops/pingap-runtime.Dockerfile")
        }
        Gateway::Direct => return Err("a proxy gateway is required".into()),
    };
    let dockerfile = [include_str!("../ops/Dockerfile.web"), runtime].join("\n");
    put(path, "ops/Dockerfile.web", dockerfile.as_bytes())?;
    frontend::write(&path.join("web"), project.frontend, project.sso)
}

pub(super) fn put(path: &Path, relative: &str, bytes: &[u8]) -> Result<()> {
    let file = path.join(relative);
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(file, bytes)?;
    Ok(())
}

pub(super) fn extract(template: &Dir<'_>, path: &Path) -> Result<()> {
    fs::create_dir_all(path)?;
    template.extract(path)?;
    Ok(())
}
