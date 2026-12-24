//! Opt-in composition of typed Rapid endpoints with Lilyco's command registry.
//! Command calls go through the same Axum router as HTTP requests.

mod discovery;
mod request;

use std::{collections::BTreeMap, future::Future, sync::Arc};

use axum::{http::HeaderMap, Router};
use lilyco_core::{
    registry::{JsonInput, RegisteredCommand, Registry, RegistryError},
    safety::SafetyTier,
    schema::{ArgKind, ArgSchema, CommandSchema},
    AppError,
};
#[cfg(feature = "rapid-sso")]
pub use rapid_server::sso;
pub use rapid_server::{config::Config, Api, ApiError, StartupError};
use schemars::{JsonSchema, SchemaGenerator};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use tokio::runtime::{Handle, RuntimeFlavor};

use self::request::{Dispatch, Transport};

const INPUT: &str = "input";

#[derive(Debug, thiserror::Error)]
pub enum IntegrationError {
    #[error(transparent)]
    Rapid(#[from] StartupError),
    #[error(transparent)]
    Registry(#[from] RegistryError),
    #[error("Rapid composition requires a running multithreaded Tokio runtime")]
    Runtime,
    #[error("invalid Lilyco command name: {0}")]
    InvalidName(String),
    #[error("JSON POST command {0} must have a safety tier above ReadOnly")]
    ReadOnlyPost(String),
}

/// The identifier, description and optional safety tier shown by Lilyco.
pub struct Operation {
    name: String,
    about: String,
    safety: Option<SafetyTier>,
}

impl Operation {
    pub fn new(name: impl Into<String>, about: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            about: about.into(),
            safety: None,
        }
    }

    /// GET defaults to ReadOnly and POST defaults to Confirm.
    pub fn with_safety(mut self, safety: SafetyTier) -> Self {
        self.safety = Some(safety);
        self
    }
}

struct Binding {
    operation: Operation,
    path: String,
    transport: Transport,
    input: Option<JsonInput>,
}

impl Binding {
    fn safety(&self) -> SafetyTier {
        self.operation
            .safety
            .unwrap_or(self.transport.default_safety())
    }

    fn command(&self, dispatch: Dispatch) -> RegisteredCommand {
        let mut args = Vec::new();
        if self.input.is_some() {
            args.push(ArgSchema {
                name: INPUT.into(),
                about: "Request body or parameters as JSON".into(),
                kind: ArgKind::Text,
                required: true,
                default: None,
            });
        }
        let schema = CommandSchema {
            name: self.operation.name.clone(),
            about: self.operation.about.clone(),
            args,
            subcommands: Vec::new(),
            safety: self.safety(),
        };

        let transport = self.transport;
        let path = self.path.clone();
        let handler = Arc::new(
            move |ctx: &lilyco_core::Context, args: &serde_json::Value| {
                if ctx.is_cancelled() {
                    return Err(AppError::Cancelled);
                }
                dispatch.call(transport.request(&path, args)?)
            },
        );
        RegisteredCommand::new(&self.operation.name, schema).with_handler(handler)
    }
}

/// Collect the Rapid routes that should also appear as Lilyco commands.
#[derive(Default)]
pub struct RapidApp {
    api: Api,
    bindings: BTreeMap<String, Binding>,
}

impl RapidApp {
    pub fn new() -> Self {
        Self::default()
    }

    /// Configure ordinary Rapid resources and routes. They do not become Lilyco commands.
    pub fn api_mut(&mut self) -> &mut Api {
        &mut self.api
    }

    pub fn get<O, F, R>(
        &mut self,
        operation: Operation,
        path: &str,
        handler: F,
    ) -> Result<(), IntegrationError>
    where
        O: Serialize + JsonSchema + 'static,
        F: Fn() -> R + Clone + Send + Sync + 'static,
        R: Future<Output = Result<O, ApiError>> + Send + 'static,
    {
        self.check_operation(&operation, Transport::Get)?;
        self.api.get(path, handler)?;
        self.insert(operation, path, Transport::Get, None);
        Ok(())
    }

    pub fn get_query<I, O, F, R>(
        &mut self,
        operation: Operation,
        path: &str,
        handler: F,
    ) -> Result<(), IntegrationError>
    where
        I: DeserializeOwned + JsonSchema + Send + 'static,
        O: Serialize + JsonSchema + 'static,
        F: Fn(I) -> R + Clone + Send + Sync + 'static,
        R: Future<Output = Result<O, ApiError>> + Send + 'static,
    {
        let transport = Transport::Query(validate::<I>);
        self.check_operation(&operation, transport)?;
        self.api.get_query(path, handler)?;
        self.insert(operation, path, transport, Some(tool_input::<I>()));
        Ok(())
    }

    pub fn get_path<I, O, F, R>(
        &mut self,
        operation: Operation,
        path: &str,
        handler: F,
    ) -> Result<(), IntegrationError>
    where
        I: DeserializeOwned + JsonSchema + Send + 'static,
        O: Serialize + JsonSchema + 'static,
        F: Fn(I) -> R + Clone + Send + Sync + 'static,
        R: Future<Output = Result<O, ApiError>> + Send + 'static,
    {
        let transport = Transport::Path(validate::<I>);
        self.check_operation(&operation, transport)?;
        self.api.get_path(path, handler)?;
        self.insert(operation, path, transport, Some(tool_input::<I>()));
        Ok(())
    }

    pub fn post_json<I, O, F, R>(
        &mut self,
        operation: Operation,
        path: &str,
        handler: F,
    ) -> Result<(), IntegrationError>
    where
        I: DeserializeOwned + JsonSchema + Send + 'static,
        O: Serialize + JsonSchema + 'static,
        F: Fn(I) -> R + Clone + Send + Sync + 'static,
        R: Future<Output = Result<O, ApiError>> + Send + 'static,
    {
        self.check_operation(&operation, Transport::Json)?;
        self.api.post_json(path, handler)?;
        self.insert(operation, path, Transport::Json, Some(tool_input::<I>()));
        Ok(())
    }

    /// Connect the Rapid store and build its router. Keep the multithreaded
    /// Tokio runtime alive while Lilyco serves the registry.
    pub async fn connect(self, config: &Config) -> Result<ConnectedRapid, IntegrationError> {
        let runtime = Handle::try_current().map_err(|_| IntegrationError::Runtime)?;
        if runtime.runtime_flavor() != RuntimeFlavor::MultiThread {
            return Err(IntegrationError::Runtime);
        }
        let router = self.api.connect(config).await?;
        let router = discovery::attach(router, &config.project.name, &self.bindings);
        Ok(ConnectedRapid {
            bindings: self.bindings,
            dispatch: Dispatch::new(router, runtime),
        })
    }

    fn check_operation(
        &self,
        operation: &Operation,
        transport: Transport,
    ) -> Result<(), IntegrationError> {
        let name = &operation.name;
        if !name.starts_with(|character: char| character.is_ascii_lowercase())
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        {
            return Err(IntegrationError::InvalidName(name.clone()));
        }
        if self.bindings.contains_key(name) {
            return Err(RegistryError::Duplicate(name.clone()).into());
        }
        if matches!(transport, Transport::Json) && operation.safety == Some(SafetyTier::ReadOnly) {
            return Err(IntegrationError::ReadOnlyPost(name.clone()));
        }
        Ok(())
    }

    fn insert(
        &mut self,
        operation: Operation,
        path: &str,
        transport: Transport,
        input: Option<JsonInput>,
    ) {
        self.bindings.insert(
            operation.name.clone(),
            Binding {
                operation,
                path: path.to_owned(),
                transport,
                input,
            },
        );
    }
}

/// A connected Rapid router and the Lilyco commands backed by it.
pub struct ConnectedRapid {
    bindings: BTreeMap<String, Binding>,
    dispatch: Dispatch,
}

impl ConnectedRapid {
    /// Apply application HTTP middleware before obtaining the router or
    /// registering commands so both transports use the configured middleware.
    pub fn map_router(mut self, configure: impl FnOnce(Router) -> Router) -> Self {
        self.dispatch.router = configure(self.dispatch.router);
        self
    }

    /// Supply trusted request credentials for registry calls, e.g. the current
    /// local user's bearer token. The HTTP router reads network credentials normally.
    pub fn with_credentials(mut self, headers: HeaderMap) -> Self {
        self.dispatch.headers = headers;
        self
    }

    /// Serve this router using the normal Rapid/Axum HTTP entry point.
    pub fn router(&self) -> Router {
        self.dispatch.router.clone()
    }

    /// Register commands for the existing Lilyco CLI, Web and MCP entry points.
    /// Set the registry's safety policy before adding commands.
    pub fn register_commands(&self, registry: &mut Registry) -> Result<(), RegistryError> {
        for name in self.bindings.keys() {
            if registry.contains(name) {
                return Err(RegistryError::Duplicate(name.clone()));
            }
        }
        for binding in self.bindings.values() {
            let command = binding.command(self.dispatch.clone());
            match &binding.input {
                Some(input) => registry.register_json(command, input.clone())?,
                None => registry.register(command)?,
            }
        }
        Ok(())
    }
}

#[derive(JsonSchema)]
#[schemars(deny_unknown_fields)]
struct ToolArguments<I> {
    #[allow(dead_code)]
    input: I,
}

fn tool_input<I: JsonSchema>() -> JsonInput {
    let schema = SchemaGenerator::default()
        .into_root_schema_for::<ToolArguments<I>>()
        .to_value();
    JsonInput::new(INPUT, schema)
}

fn validate<I: DeserializeOwned>(input: &Value) -> Result<(), AppError> {
    I::deserialize(input)
        .map(|_| ())
        .map_err(|error| AppError::InvalidArg(format!("Invalid HTTP parameters: {error}")))
}
