use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use futures_util::StreamExt;
use lilyco_core::{ArgKind, CommandSchema};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tempfile::TempDir;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use super::state::{Artifact, JobFailure, Store};

const MAX_BINDINGS: usize = 8;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct JobRequest {
    pub command: String,
    #[serde(default)]
    pub args: Map<String, Value>,
    #[serde(default)]
    pub inputs: BTreeMap<String, Uuid>,
    #[serde(default)]
    pub outputs: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct UploadQuery {
    pub name: String,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub(super) struct FileReceipt {
    pub id: Uuid,
    pub name: String,
    pub size: u64,
}

pub(super) struct UploadedFile {
    directory: TempDir,
    pub name: String,
    pub size: u64,
    pub created: Instant,
}

impl UploadedFile {
    fn path(&self) -> PathBuf {
        self.directory.path().join(stored_name(&self.name))
    }
}

pub(super) enum UploadError {
    TooLarge,
    Timeout,
    Body,
    Storage(io::Error),
}

pub(super) async fn receive(
    name: String,
    body: Body,
    limit: u64,
) -> Result<UploadedFile, UploadError> {
    let directory = tempfile::Builder::new()
        .prefix("lilyco-upload-")
        .tempdir()
        .map_err(UploadError::Storage)?;
    let file = tokio::fs::File::create(directory.path().join(stored_name(&name)))
        .await
        .map_err(UploadError::Storage)?;
    let size = tokio::time::timeout(Duration::from_secs(120), write_body(file, body, limit))
        .await
        .map_err(|_| UploadError::Timeout)??;
    Ok(UploadedFile {
        directory,
        name,
        size,
        created: Instant::now(),
    })
}

async fn write_body(mut file: tokio::fs::File, body: Body, limit: u64) -> Result<u64, UploadError> {
    let mut stream = body.into_data_stream();
    let mut size = 0u64;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| UploadError::Body)?;
        size = size.saturating_add(chunk.len() as u64);
        if size > limit {
            return Err(UploadError::TooLarge);
        }
        file.write_all(&chunk).await.map_err(UploadError::Storage)?;
    }
    file.flush().await.map_err(UploadError::Storage)?;
    Ok(size)
}

/// Display names are used in Content-Disposition. Disk names are generated independently.
pub(super) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !matches!(name, "." | "..")
        && name
            .chars()
            .all(|ch| !ch.is_control() && !matches!(ch, '/' | '\\'))
}

fn stored_name(display_name: &str) -> String {
    match display_name.rsplit_once('.') {
        Some((_, ext))
            if !ext.is_empty()
                && ext.len() <= 16
                && ext.bytes().all(|ch| ch.is_ascii_alphanumeric()) =>
        {
            format!("file.{ext}")
        }
        _ => "file".into(),
    }
}

pub(super) fn content_disposition(name: &str) -> String {
    use std::fmt::Write;
    let fallback = stored_name(name);
    let mut encoded = String::new();
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
            encoded.push(char::from(b));
        } else {
            let _ = write!(encoded, "%{b:02X}");
        }
    }
    format!("attachment; filename=\"{fallback}\"; filename*=UTF-8''{encoded}")
}

pub(super) struct PendingArtifact {
    pub argument: String,
    pub name: String,
    pub index: usize,
}

pub(super) enum BindingError {
    Invalid(String),
    UnknownFile,
    Storage(io::Error),
}

pub(super) struct Bindings {
    inputs: Vec<(String, Arc<UploadedFile>)>,
    outputs: Vec<PendingArtifact>,
}

impl Bindings {
    pub fn resolve(
        request: &JobRequest,
        schema: &CommandSchema,
        store: &Store,
    ) -> Result<Self, BindingError> {
        if request.inputs.len() + request.outputs.len() > MAX_BINDINGS {
            return Err(BindingError::Invalid(
                "At most eight path bindings are supported".into(),
            ));
        }
        validate_bindings(request, schema)?;
        let mut inputs = Vec::new();
        let mut size = 0u64;
        for (argument, id) in &request.inputs {
            let file = store.file(*id).ok_or(BindingError::UnknownFile)?;
            size = size.saturating_add(file.size);
            if size > store.options.max_file_bytes {
                return Err(BindingError::Invalid(
                    "Combined input files exceed the job size limit".into(),
                ));
            }
            inputs.push((argument.clone(), file));
        }
        let outputs = request
            .outputs
            .iter()
            .enumerate()
            .map(|(index, (argument, name))| PendingArtifact {
                argument: argument.clone(),
                name: name.clone(),
                index,
            })
            .collect();
        Ok(Self { inputs, outputs })
    }

    pub async fn stage(
        self,
        directory: &Path,
        args: &mut Map<String, Value>,
    ) -> Result<Vec<PendingArtifact>, BindingError> {
        for (index, (argument, source)) in self.inputs.into_iter().enumerate() {
            let target = directory
                .join("inputs")
                .join(index.to_string())
                .join(stored_name(&source.name));
            make_parent(&target).await?;
            tokio::fs::copy(source.path(), &target)
                .await
                .map_err(BindingError::Storage)?;
            args.insert(argument, Value::String(path_string(&target)?));
        }
        for output in &self.outputs {
            let target = output.path(directory);
            make_parent(&target).await?;
            args.insert(
                output.argument.clone(),
                Value::String(path_string(&target)?),
            );
        }
        Ok(self.outputs)
    }
}

fn path_string(path: &Path) -> Result<String, BindingError> {
    path.to_str().map(str::to_owned).ok_or_else(|| {
        BindingError::Storage(io::Error::new(
            io::ErrorKind::InvalidData,
            "Temporary directory is not UTF-8",
        ))
    })
}

async fn make_parent(path: &Path) -> Result<(), BindingError> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(BindingError::Storage)?;
    }
    Ok(())
}

fn validate_bindings(request: &JobRequest, schema: &CommandSchema) -> Result<(), BindingError> {
    for (argument, name) in &request.outputs {
        let allows_output = schema.args.iter().any(|arg| {
            arg.name == *argument && matches!(arg.kind, ArgKind::Path { must_exist: false })
        });
        if !valid_name(name) || !allows_output {
            return Err(BindingError::Invalid(format!(
                "Invalid output binding for {argument}"
            )));
        }
    }
    for argument in request.inputs.keys() {
        let path_arg = schema
            .args
            .iter()
            .any(|arg| arg.name == *argument && matches!(arg.kind, ArgKind::Path { .. }));
        if !path_arg || request.outputs.contains_key(argument) {
            return Err(BindingError::Invalid(format!(
                "Invalid input binding for {argument}"
            )));
        }
    }
    for arg in &schema.args {
        let bound =
            request.inputs.contains_key(&arg.name) || request.outputs.contains_key(&arg.name);
        if path_kind(&arg.kind)
            && (request.args.contains_key(&arg.name) || (!bound && arg.default.is_some()))
        {
            return Err(BindingError::Invalid(format!(
                "Path argument {} requires a managed file binding",
                arg.name
            )));
        }
    }
    Ok(())
}

fn path_kind(kind: &ArgKind) -> bool {
    match kind {
        ArgKind::Path { .. } => true,
        ArgKind::List { item } => path_kind(item),
        _ => false,
    }
}

impl PendingArtifact {
    fn path(&self, directory: &Path) -> PathBuf {
        artifact_path(directory, self.index, &self.name)
    }
}

pub(super) fn artifact_path(directory: &Path, index: usize, name: &str) -> PathBuf {
    directory
        .join("outputs")
        .join(index.to_string())
        .join(stored_name(name))
}

pub(super) fn collect_artifacts(
    directory: &Path,
    outputs: &[PendingArtifact],
    limit: u64,
) -> Result<Vec<Artifact>, JobFailure> {
    let mut total = 0u64;
    let mut found = Vec::new();
    for output in outputs {
        let path = output.path(directory);
        let size = regular_artifact_size(directory, &path).map_err(|_| JobFailure {
            code: "E_ARTIFACT_MISSING",
            message: format!(
                "Output {} was not produced as a regular file",
                output.argument
            ),
        })?;
        total = total.saturating_add(size);
        if total > limit {
            return Err(JobFailure {
                code: "E_ARTIFACT_TOO_LARGE",
                message: "Combined output files exceed the job size limit".into(),
            });
        }
        found.push(Artifact {
            argument: output.argument.clone(),
            name: output.name.clone(),
            size,
        });
    }
    Ok(found)
}

pub(super) fn regular_artifact_size(directory: &Path, path: &Path) -> io::Result<u64> {
    let metadata = std::fs::symlink_metadata(path)?;
    let output_root = directory.canonicalize()?.join("outputs");
    if !metadata.file_type().is_file() || !path.canonicalize()?.starts_with(output_root) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Output is outside its job directory or is not a regular file",
        ));
    }
    Ok(metadata.len())
}
