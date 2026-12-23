use std::{error::Error, fs, path::Path, process::Command};

use clap::Subcommand;
use rapid_server::commerce::CatalogBatch;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Subcommand)]
pub enum Action {
    /// Validate a declarative catalog.toml (SPU -> SKU -> Promotions) without touching any server.
    Validate {
        /// Path to catalog.toml
        file: std::path::PathBuf,
        /// Print the normalized JSON import payload to stdout.
        #[arg(long)]
        json: bool,
    },
    /// Push a declarative catalog.toml to a Lilyco Storefront Admin API (/api/v1/admin/store/import).
    Push {
        /// Path to catalog.toml
        file: std::path::PathBuf,
        /// Base URL of the account/store API (e.g. https://lilyco42.top).
        #[arg(long, default_value = "https://lilyco42.top")]
        api: String,
        /// Admin token (or set LILYCO_ADMIN_TOKEN env var).
        #[arg(long, env = "LILYCO_ADMIN_TOKEN")]
        admin_token: String,
        /// Run server-side dry-run validation without mutating D1.
        #[arg(long)]
        dry_run: bool,
    },
}

pub fn run(action: Action) -> Result<()> {
    match action {
        Action::Validate { file, json } => {
            let batch = load_and_validate(&file)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&batch)?);
            } else {
                println!(
                    "OK: {} validated ({} products, {} SKUs, {} promotions)",
                    file.display(),
                    batch.products.len(),
                    batch.skus.len(),
                    batch.promotions.len()
                );
            }
            Ok(())
        }
        Action::Push {
            file,
            api,
            admin_token,
            dry_run,
        } => {
            let batch = load_and_validate(&file)?;
            let mut payload = serde_json::to_value(&batch)?;
            if let Some(obj) = payload.as_object_mut() {
                obj.insert("dry_run".to_owned(), serde_json::Value::Bool(dry_run));
            }
            let endpoint = format!("{}/api/v1/admin/store/import", api.trim_end_matches('/'));
            let body = serde_json::to_string(&payload)?;
            let output = Command::new("curl")
                .args([
                    "-fsS",
                    "-X",
                    "POST",
                    &endpoint,
                    "-H",
                    "Content-Type: application/json",
                    "-H",
                    &format!("X-Admin-Token: {admin_token}"),
                    "--data-binary",
                    &body,
                ])
                .output()?;
            if !output.status.success() {
                return Err(format!(
                    "import failed ({}): {}",
                    output.status,
                    String::from_utf8_lossy(&output.stderr)
                )
                .into());
            }
            println!("{}", String::from_utf8_lossy(&output.stdout));
            Ok(())
        }
    }
}

fn load_and_validate(path: &Path) -> Result<CatalogBatch> {
    let raw = fs::read_to_string(path)?;
    let batch = CatalogBatch::from_toml_str(&raw)?;
    if let Err(errors) = batch.validate() {
        return Err(format!("catalog validation failed:\n  - {}", errors.join("\n  - ")).into());
    }
    Ok(batch)
}
