mod files;
mod state;

use std::convert::Infallible;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{FromRequestParts, Path, Query};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, StatusCode, Uri};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Extension, Json, Router};
use futures_util::StreamExt;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio_util::io::ReaderStream;
use uuid::Uuid;

use crate::error::ApiError;
use crate::routes::{check_access, find_command, validate_arguments, ServeState};

use files::{
    artifact_path, content_disposition, receive, valid_name, BindingError, Bindings, FileReceipt,
    JobRequest, UploadError, UploadQuery,
};
use state::{DeleteJob, FrameData, Job, JobStatus, Store, Work};

pub use state::JobOptions;

pub(crate) type JobStore = Arc<Store>;

pub(crate) fn schemas() -> serde_json::Map<String, Value> {
    use lilyco_core::progress::Progress;
    use schemars::gen::SchemaSettings;
    let mut generator = SchemaSettings::draft2019_09()
        .with(|options| options.definitions_path = "#/components/schemas/".into())
        .into_generator();
    let _ = generator.subschema_for::<JobRequest>();
    let _ = generator.subschema_for::<FileReceipt>();
    let _ = generator.subschema_for::<state::JobSnapshot>();
    let _ = generator.subschema_for::<Progress>();
    generator
        .take_definitions()
        .into_iter()
        .map(|(name, schema)| (name, serde_json::json!(schema)))
        .collect()
}

pub(crate) fn new_store(options: JobOptions) -> JobStore {
    Arc::new(Store::new(options))
}

pub(crate) fn attach(router: Router<Arc<ServeState>>, store: JobStore) -> Router<Arc<ServeState>> {
    router.nest(
        "/api/v1/managed",
        Router::new()
            .route("/files", post(upload))
            .route("/files/{id}", delete(delete_file))
            .route("/jobs", post(submit))
            .route("/jobs/{id}", get(status).delete(delete_job))
            .route("/jobs/{id}/cancel", post(cancel))
            .route("/jobs/{id}/events", get(events))
            .route("/jobs/{id}/artifacts/{argument}", get(artifact))
            .layer(Extension(store)),
    )
}

struct Access {
    state: Arc<ServeState>,
    store: JobStore,
    headers: HeaderMap,
}

impl FromRequestParts<Arc<ServeState>> for Access {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<ServeState>,
    ) -> Result<Self, Response> {
        check_access(state, &parts.headers).map_err(|error| *error)?;
        if state.config.security.auth_token.is_none() {
            if !state.config.bind_addr().ip().is_loopback() {
                return Err(ApiError::unauthorized(
                    "Configure a bearer token for managed jobs on a non-loopback address",
                ));
            }
            if let Some(origin) = parts.headers.get(header::ORIGIN) {
                let allowed = origin.to_str().is_ok_and(|origin| {
                    state
                        .config
                        .security
                        .cors_origins
                        .iter()
                        .any(|configured| configured.trim() == origin)
                        || local_origin(origin)
                });
                if !allowed {
                    return Err(ApiError::safety_denied(
                        "E_ORIGIN",
                        "Origin is not allowed to access local jobs",
                        "Use a trusted origin or configure bearer authentication",
                    ));
                }
            }
        }
        let store = parts
            .extensions
            .get::<JobStore>()
            .cloned()
            .ok_or_else(|| ApiError::runtime("Job store is unavailable".into()))?;
        Ok(Self {
            state: state.clone(),
            store,
            headers: parts.headers.clone(),
        })
    }
}

fn local_origin(origin: &str) -> bool {
    let Ok(uri) = origin.parse::<Uri>() else {
        return false;
    };
    matches!(uri.scheme_str(), Some("http" | "https"))
        && uri.host().is_some_and(|host| {
            host.eq_ignore_ascii_case("localhost")
                || host
                    .trim_matches(['[', ']'])
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback())
        })
}

struct Resource<T>(T);

impl<S: Send + Sync, T: DeserializeOwned + Send> FromRequestParts<S> for Resource<T> {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Response> {
        Path::<T>::from_request_parts(parts, state)
            .await
            .map(|Path(value)| Self(value))
            .map_err(|_| ApiError::validation("Invalid resource identifier".into()))
    }
}

async fn upload(
    access: Access,
    query: Result<Query<UploadQuery>, QueryRejection>,
    body: Body,
) -> Response {
    let Ok(Query(query)) = query else {
        return ApiError::validation(
            "Provide a valid file name in the name query parameter".into(),
        );
    };
    if !valid_name(&query.name) {
        return ApiError::validation(
            "Provide a file name without a directory or control characters".into(),
        );
    }
    let Ok(_permit) = access.store.uploads.clone().try_acquire_owned() else {
        return capacity();
    };
    let file = match receive(query.name, body, access.store.options.max_file_bytes).await {
        Ok(file) => file,
        Err(UploadError::TooLarge) => {
            return ApiError::respond(
                StatusCode::PAYLOAD_TOO_LARGE,
                "E_FILE_TOO_LARGE",
                "Upload exceeds the configured size limit",
                "Upload a smaller file",
            )
        }
        Err(UploadError::Timeout) => {
            return ApiError::respond(
                StatusCode::REQUEST_TIMEOUT,
                "E_UPLOAD_TIMEOUT",
                "Upload did not finish in time",
                "Retry the upload",
            )
        }
        Err(UploadError::Body) => {
            return ApiError::validation("Could not read the upload body".into())
        }
        Err(UploadError::Storage(error)) => return storage_error(error),
    };
    let id = Uuid::new_v4();
    let receipt = FileReceipt {
        id,
        name: file.name.clone(),
        size: file.size,
    };
    if !access.store.insert_file(id, file) {
        return capacity();
    }
    (
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(receipt),
    )
        .into_response()
}

async fn submit(access: Access, request: Result<Json<JobRequest>, JsonRejection>) -> Response {
    let mut request = match request {
        Ok(Json(request)) => request,
        Err(error) => return ApiError::json_rejection(error),
    };
    let cmd = match find_command(&access.state, &access.headers, &request.command) {
        Ok(cmd) => cmd,
        Err(error) => return *error,
    };
    let Some(handler) = cmd.handler.clone() else {
        return ApiError::runtime("Command has no registered handler".into());
    };
    let Ok(permit) = access.store.workers.clone().try_acquire_owned() else {
        return capacity();
    };
    let bindings = match Bindings::resolve(&request, &cmd.schema, &access.store) {
        Ok(bindings) => bindings,
        Err(error) => return binding_error(error),
    };
    let directory = match tempfile::Builder::new().prefix("lilyco-job-").tempdir() {
        Ok(directory) => directory,
        Err(error) => return storage_error(error),
    };
    let outputs = match bindings.stage(directory.path(), &mut request.args).await {
        Ok(outputs) => outputs,
        Err(error) => return binding_error(error),
    };
    let args = Value::Object(request.args);
    if let Err(error) = validate_arguments(&cmd.schema, &args, true) {
        return *error;
    }
    let id = Uuid::new_v4();
    let job = Arc::new(Job::new(id, cmd.schema.name.clone(), directory));
    if !access.store.insert_job(id, job.clone()) {
        return capacity();
    }
    let snapshot = job.snapshot();
    let work = Work {
        handler,
        args,
        outputs,
        max_file_bytes: access.store.options.max_file_bytes,
    };
    job.run(work, permit);
    (
        StatusCode::ACCEPTED,
        [
            (header::LOCATION, format!("/api/v1/managed/jobs/{id}")),
            (header::CACHE_CONTROL, "no-store".into()),
        ],
        Json(snapshot),
    )
        .into_response()
}

async fn status(access: Access, Resource(id): Resource<Uuid>) -> Response {
    match access.store.job(id) {
        Some(job) => snapshot(job.snapshot()),
        None => missing("job"),
    }
}

async fn cancel(access: Access, Resource(id): Resource<Uuid>) -> Response {
    match access.store.job(id) {
        Some(job) => snapshot(job.cancel()),
        None => missing("job"),
    }
}

async fn delete_job(access: Access, Resource(id): Resource<Uuid>) -> Response {
    match access.store.delete_job(id) {
        DeleteJob::Deleted => StatusCode::NO_CONTENT.into_response(),
        DeleteJob::Missing => missing("job"),
        DeleteJob::Running => ApiError::respond(
            StatusCode::CONFLICT,
            "E_JOB_RUNNING",
            "Job is still running",
            "Cancel the job or wait for it to finish",
        ),
    }
}

async fn delete_file(access: Access, Resource(id): Resource<Uuid>) -> Response {
    if access.store.delete_file(id) {
        StatusCode::NO_CONTENT.into_response()
    } else {
        missing("uploaded file")
    }
}

async fn events(access: Access, Resource(id): Resource<Uuid>) -> Response {
    let Some(job) = access.store.job(id) else {
        return missing("job");
    };
    let mut cursor = match access.headers.get("last-event-id") {
        None => 0,
        Some(value) => match value.to_str().ok().and_then(|text| text.parse().ok()) {
            Some(cursor) => cursor,
            None => {
                return ApiError::validation("Last-Event-ID must be a nonnegative integer".into())
            }
        },
    };
    let mut updates = job.subscribe();
    let stream = async_stream::stream! {
        loop {
            let (frames, finished) = job.frames_after(cursor);
            for frame in frames {
                cursor = frame.id;
                let event = Event::default().id(frame.id.to_string());
                let encoded = match frame.data {
                    FrameData::Progress(progress) => event.event("progress").json_data(&*progress),
                    FrameData::Snapshot(snapshot) => event.event("snapshot").json_data(&*snapshot),
                };
                if let Ok(event) = encoded {
                    yield Ok::<_, Infallible>(event);
                }
            }
            if finished || updates.changed().await.is_err() {
                break;
            }
        }
    };
    (
        [(header::CACHE_CONTROL, "no-store")],
        Sse::new(stream).keep_alive(KeepAlive::default()),
    )
        .into_response()
}

async fn artifact(access: Access, Resource((id, argument)): Resource<(Uuid, String)>) -> Response {
    let Some(job) = access.store.job(id) else {
        return missing("job");
    };
    let current = job.snapshot();
    if current.status != JobStatus::Succeeded {
        return missing("artifact");
    }
    let Some((index, artifact)) = current
        .artifacts
        .iter()
        .enumerate()
        .find(|(_, item)| item.argument == argument)
    else {
        return missing("artifact");
    };
    let path = artifact_path(job.directory(), index, &artifact.name);
    // The command has joined. This file was validated before its metadata was published.
    let file = match tokio::fs::File::open(path).await {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return missing("artifact"),
        Err(error) => return storage_error(error),
    };
    let stream = async_stream::stream! {
        let _job = job;
        let mut reader = ReaderStream::new(file);
        while let Some(chunk) = reader.next().await {
            yield chunk;
        }
    };
    (
        [
            (header::CONTENT_TYPE, "application/octet-stream".into()),
            (
                header::CONTENT_DISPOSITION,
                content_disposition(&artifact.name),
            ),
            (header::CONTENT_LENGTH, artifact.size.to_string()),
            (header::CACHE_CONTROL, "no-store".into()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".into()),
        ],
        Body::from_stream(stream),
    )
        .into_response()
}

fn snapshot(value: state::JobSnapshot) -> Response {
    ([(header::CACHE_CONTROL, "no-store")], Json(value)).into_response()
}

fn capacity() -> Response {
    ApiError::respond(
        StatusCode::SERVICE_UNAVAILABLE,
        "E_JOB_CAPACITY",
        "Managed file or job capacity has been reached",
        "Wait for an active request or delete a completed job or upload",
    )
}

fn missing(kind: &str) -> Response {
    ApiError::respond(
        StatusCode::NOT_FOUND,
        "E_RESOURCE_NOT_FOUND",
        format!("Unknown or expired {kind}"),
        "Use an ID from a successful upload or job submission",
    )
}

fn storage_error(error: std::io::Error) -> Response {
    eprintln!("lilyco-serve managed storage: {error}");
    ApiError::runtime("Managed file storage is unavailable".into())
}

fn binding_error(error: BindingError) -> Response {
    match error {
        BindingError::Invalid(message) => ApiError::validation(message),
        BindingError::UnknownFile => missing("uploaded file"),
        BindingError::Storage(error) => storage_error(error),
    }
}
