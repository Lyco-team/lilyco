use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn rapid(path: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lilyco-rapid"))
        .current_dir(path)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn presets_generate_portable_paths_and_refuse_to_overwrite() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    for (name, kind, fullstack) in [("notes", "fullstack", true), ("service", "api", false)] {
        let output = rapid(root, &["new", name, "--preset", kind]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let product = root.join(name);
        assert!(product.join("core/src/lib.rs").is_file());
        assert!(product.join("server/src/app.rs").is_file());
        assert!(product.join("compose.yaml").is_file());
        assert_eq!(product.join("web/package.json").exists(), fullstack);
        assert!(
            fs::read_to_string(product.join("Cargo.toml"))
                .unwrap()
                .contains("rapid-server = { version = \"0.1.8\"")
        );
        assert_eq!(product.join("web/pnpm-workspace.yaml").exists(), fullstack);
        let metadata = Command::new("cargo")
            .current_dir(&product)
            .args(["metadata", "--no-deps", "--format-version", "1"])
            .output()
            .unwrap();
        assert!(
            metadata.status.success(),
            "{}",
            String::from_utf8_lossy(&metadata.stderr)
        );
        assert!(!rapid(root, &["new", name]).status.success());
    }
    assert!(!rapid(root, &["new", "../escape"]).status.success());
}

#[test]
fn auth_generation_includes_migration_and_login_route() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let output = rapid(root, &["new", "student", "--preset", "api", "--auth"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let product = root.join("student");
    assert!(product.join("server/migrations/auth.sql").is_file());
    let lib = fs::read_to_string(product.join("server/src/lib.rs")).unwrap();
    assert!(lib.contains("auth::router"));
    let manifest = fs::read_to_string(product.join("Cargo.toml")).unwrap();
    assert!(manifest.contains("features = [\"auth\"]"));
}

#[test]
fn antd_generation_uses_antd_starter_without_lock() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let output = rapid(
        root,
        &[
            "new",
            "admin",
            "--preset",
            "fullstack",
            "--ui",
            "react",
            "--ui-kit",
            "antd",
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let product = root.join("admin");
    let package = fs::read_to_string(product.join("web/package.json")).unwrap();
    assert!(package.contains("\"antd\""));
    let app = fs::read_to_string(product.join("web/src/App.tsx")).unwrap();
    assert!(app.contains("from \"antd\""));
    assert!(!product.join("web/pnpm-lock.yaml").exists());
}

#[test]
fn database_drivers_and_gateways_generate_independent_configuration() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let output = rapid(
        root,
        &[
            "new",
            "dashboard",
            "--db",
            "postgres",
            "--db-driver",
            "seaorm",
            "--gateway",
            "pingap",
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let workspace = root.join("dashboard");
    let settings = fs::read_to_string(workspace.join("Rapid.toml")).unwrap();
    assert!(settings.contains("engine = \"postgres\""));
    assert!(settings.contains("driver = \"seaorm\""));
    let manifest = fs::read_to_string(workspace.join("server/Cargo.toml")).unwrap();
    assert!(manifest.contains("default = [\"seaorm\"]"));
    let dockerfile = fs::read_to_string(workspace.join("ops/Dockerfile.web")).unwrap();
    assert!(dockerfile.contains("FROM vicanso/pingap:"));
    assert!(workspace.join("ops/Pingap.toml").is_file());
    assert!(workspace.join("compose.override.yaml").is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            workspace
                .join(".env")
                .metadata()
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
    assert!(
        !rapid(
            root,
            &["new", "invalid", "--db", "mysql", "--db-driver", "rusqlite"]
        )
        .status
        .success()
    );
    assert!(!root.join("invalid").exists());
}

#[test]
fn resource_generator_checks_input_and_writes_once() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    assert!(rapid(root, &["new", "journal"]).status.success());
    let project = root.join("journal");
    let generate = [
        "generate",
        "resource",
        "log-entries",
        "--field",
        "type:string",
        "--field",
        "count:i32",
    ];
    assert!(rapid(&project, &generate).status.success());
    assert!(!rapid(&project, &generate).status.success());
    let source = fs::read_to_string(project.join("core/resources/log_entries.rs")).unwrap();
    assert!(source.contains("pub r#type: String"));
    assert!(source.contains("pub r#count: i32"));
    assert!(
        !rapid(
            &project,
            &[
                "generate", "resource", "oops", "--field", "x:string", "--field", "x:bool"
            ]
        )
        .status
        .success()
    );
    assert!(!project.join("core/resources/oops.rs").exists());
}

#[test]
fn frontend_preview_leaves_existing_project_files_in_place() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    assert!(
        rapid(
            root,
            &["new", "switcher", "--ui", "react", "--ui-kit", "native"]
        )
        .status
        .success()
    );
    let project = root.join("switcher");
    let entry = project.join("web/src/components/button.tsx");
    let original = fs::read(&entry).unwrap();
    assert!(
        std::str::from_utf8(&original)
            .unwrap()
            .contains("rapid-button")
    );
    let config = fs::read(project.join("Rapid.toml")).unwrap();

    let invalid = ["generate", "frontend", "--ui", "vue", "--ui-kit", "shadcn"];
    assert!(!rapid(&project, &invalid).status.success());
    assert!(!project.join("web-next").exists());
    let preview = ["generate", "frontend", "--ui", "svelte"];
    assert!(rapid(&project, &preview).status.success());
    assert!(!rapid(&project, &preview).status.success());
    assert!(project.join("web-next/src/App.svelte").is_file());
    assert!(project.join("web-next/src/lib/api.ts").is_file());
    assert_eq!(fs::read(&entry).unwrap(), original);
    assert_eq!(fs::read(project.join("Rapid.toml")).unwrap(), config);
}

#[test]
fn sso_is_explicit_and_has_no_password_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(
        !rapid(root, &["new", "mixed", "--auth", "--sso"])
            .status
            .success()
    );
    assert!(!root.join("mixed").exists());
    for gateway in ["pingap", "caddy"] {
        let output = rapid(root, &["new", gateway, "--sso", "--gateway", gateway]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let app = root.join(gateway);
        let read = |file| fs::read_to_string(app.join(file)).unwrap();
        assert!(read("Cargo.toml").contains("features = [\"sso\"]"));
        assert!(read("server/src/lib.rs").contains("sso::protect(app, settings)"));
        assert!(!app.join("server/src/lib.auth.rs").exists());
        assert!(!app.join("server/migrations/auth.sql").exists());
        assert!(read("web/src/sso.ts").contains("sso = true"));
        assert!(read("web/vite.rapid.ts").contains("\"/auth\""));
        assert!(
            read(if gateway == "pingap" {
                "ops/Pingap.toml"
            } else {
                "ops/Caddyfile"
            })
            .contains("auth")
        );
        assert!(read("compose.yaml").contains("RAPID_OIDC_CLIENT_SECRET:"));
        assert!(
            rapid(&app, &["generate", "frontend", "--ui", "vue"])
                .status
                .success()
        );
        assert!(read("web-next/src/sso.ts").contains("sso = true"));
    }
}

#[test]
fn all_templates_ship_the_same_private_defaults_and_locale_checks() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["react", "vue", "svelte", "antd", "native"] {
        let option = if matches!(name, "antd" | "native") {
            "--ui-kit"
        } else {
            "--ui"
        };
        assert!(
            rapid(dir.path(), &["new", name, option, name])
                .status
                .success()
        );
        let web = dir.path().join(name).join("web");
        let read = |file| fs::read_to_string(web.join(file)).unwrap();
        assert!(read("site.toml").contains("origin = \"\""));
        assert!(read("index.html").contains("noindex,nofollow"));
        assert!(read("package.json").contains("node check.mjs &&"));
        assert!(read("src/sso.ts").contains("sso = false"));
        for path in [
            "vite.site.ts",
            "check.mjs",
            "src/controls.ts",
            "src/reactivity.ts",
            "src/strings.toml",
            "src/strings.zh-CN.toml",
        ] {
            assert!(web.join(path).is_file(), "{name}: {path}");
        }
    }
}

#[test]
fn serverless_is_independent_of_axum_and_uses_protected_production_entry() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for ui in ["react", "vue", "svelte"] {
        let output = rapid(root, &["new", ui, "--serverless", "--ui", ui]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let project = root.join(ui);
        let read = |file: &str| fs::read_to_string(project.join(file)).unwrap();
        assert!(!project.join("server").exists());
        assert!(!project.join("compose.yaml").exists());
        assert!(!read("Cargo.toml").contains("rapid-server"));
        assert!(read("worker/index.mjs").contains("identity"));
        assert!(!read("worker/index.mjs").contains("local.mjs"));
        assert!(read("worker/wrangler.json").contains("index.mjs"));
        assert!(read("web/src/sso.ts").contains("access = true"));
        assert!(read("worker/src/lib.rs").contains("app_core::register_resources!"));
        assert!(
            rapid(
                &project,
                &["generate", "resource", "books", "--field", "name:string"]
            )
            .status
            .success()
        );
        assert!(project.join("core/resources/books.rs").is_file());
        assert!(!rapid(&project.join("worker"), &["deploy"]).status.success());
        assert!(!rapid(&project, &["generate", "frontend"]).status.success());
    }
    for args in [
        &["--auth"][..],
        &["--db", "mysql"],
        &["--gateway", "caddy"],
        &["--preset", "api"],
    ] {
        let mut command = vec!["new", "bad", "--serverless"];
        command.extend_from_slice(args);
        assert!(!rapid(root, &command).status.success());
        assert!(!root.join("bad").exists());
    }
    assert!(
        !rapid(root, &["deploy", "--local", "--publish"])
            .status
            .success()
    );
    assert!(!rapid(root, &["deploy"]).status.success());
}
