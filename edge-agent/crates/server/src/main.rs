use std::{env, error::Error};

use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use serde::Serialize;
use tracer_edge_application::{AgentRepositoryError, GetAgentStatus};
use tracer_edge_domain::AgentStatus;
use tracer_edge_infrastructure::SqliteAgentStateRepository;
use tracing_subscriber::EnvFilter;

#[derive(Clone)]
struct AppState {
    repository: SqliteAgentStateRepository,
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    service: &'static str,
}

#[derive(Serialize)]
struct StatusResponse {
    mode: &'static str,
    player_connected: bool,
    cached_content_ready: bool,
    pending_events: u64,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error + Send + Sync>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| "tracer_edge_server=info".into()),
        )
        .init();

    let bind = env::var("TRACER_AGENT_BIND").unwrap_or_else(|_| "127.0.0.1:8180".into());
    let database_path =
        env::var("TRACER_AGENT_DB").unwrap_or_else(|_| "./data/edge-agent.sqlite".into());
    if let Some(parent) = std::path::Path::new(&database_path).parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let database_url = format!("sqlite://{database_path}?mode=rwc");
    let repository = SqliteAgentStateRepository::connect(&database_url).await?;
    let app = router(repository);
    let listener = tokio::net::TcpListener::bind(&bind).await?;
    tracing::info!(%bind, %database_path, "Tracer Edge Agent listening");
    axum::serve(listener, app).await?;
    Ok(())
}

fn router(repository: SqliteAgentStateRepository) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/v1/status", get(status))
        .with_state(AppState { repository })
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        service: "tracer-edge-agent",
    })
}

async fn ready(State(state): State<AppState>) -> Result<Json<HealthResponse>, StatusCode> {
    state
        .repository
        .check_connection()
        .await
        .map_err(map_repository_error)?;

    Ok(Json(HealthResponse {
        status: "ready",
        service: "tracer-edge-agent",
    }))
}

async fn status(State(state): State<AppState>) -> Result<Json<StatusResponse>, StatusCode> {
    let use_case = GetAgentStatus::new(state.repository);
    let status = use_case.execute().await.map_err(map_repository_error)?;
    Ok(Json(to_response(status)))
}

fn to_response(status: AgentStatus) -> StatusResponse {
    StatusResponse {
        mode: status.mode.as_str(),
        // Player IPC, cache inventory, and outbox integration are not wired yet.
        player_connected: false,
        cached_content_ready: false,
        pending_events: 0,
    }
}

fn map_repository_error(error: AgentRepositoryError) -> StatusCode {
    match error {
        AgentRepositoryError::Unavailable | AgentRepositoryError::InvalidMode => {
            StatusCode::SERVICE_UNAVAILABLE
        }
    }
}
