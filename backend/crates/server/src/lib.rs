use std::sync::Arc;

use axum::{
    Json, Router,
    body::Body,
    extract::State,
    http::{HeaderMap, HeaderName, Request, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use prometheus::{Encoder, HistogramVec, IntCounterVec, Opts, Registry, TextEncoder};
use serde::Serialize;
use tower_http::{
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer},
    trace::TraceLayer,
};
use tracer_application::{ContentError, ContentService};
use tracer_domain::content::ContentManifest;
use tracing::{error, info_span};

struct AppState {
    content: Arc<ContentService>,
    request_count: IntCounterVec,
    request_duration: HistogramVec,
    registry: Registry,
}

#[derive(Serialize)]
struct ManifestResponse {
    id: String,
    version: i64,
    title: String,
    content_url: String,
    sha256: String,
    size_bytes: i64,
    license: String,
}

impl From<ContentManifest> for ManifestResponse {
    fn from(manifest: ContentManifest) -> Self {
        Self {
            content_url: format!("/demo/content/{}", manifest.id),
            id: manifest.id,
            version: manifest.version,
            title: manifest.title,
            sha256: manifest.sha256,
            size_bytes: manifest.size_bytes,
            license: manifest.license,
        }
    }
}

pub async fn serve(
    bind: &str,
    content: Arc<ContentService>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!(%bind, "Tracer API listening");
    axum::serve(listener, router(content)?).await?;
    Ok(())
}

pub fn router(content: Arc<ContentService>) -> Result<Router, prometheus::Error> {
    let registry = Registry::new();
    let request_count = IntCounterVec::new(
        Opts::new(
            "tracer_content_requests_total",
            "Content manifest and object requests",
        ),
        &["operation", "result"],
    )?;
    let request_duration = HistogramVec::new(
        prometheus::HistogramOpts::new(
            "tracer_content_request_duration_seconds",
            "Duration of content manifest and object retrieval requests",
        ),
        &["operation"],
    )?;
    registry.register(Box::new(request_count.clone()))?;
    registry.register(Box::new(request_duration.clone()))?;
    let state = Arc::new(AppState {
        content,
        request_count,
        request_duration,
        registry,
    });
    let request_id = HeaderName::from_static("x-request-id");

    Ok(Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/metrics", get(metrics))
        .route("/demo/manifest.json", get(demo_manifest))
        .route("/demo/content/{content_id}", get(demo_content))
        .with_state(state)
        .layer(PropagateRequestIdLayer::new(request_id.clone()))
        .layer(SetRequestIdLayer::new(request_id, MakeRequestUuid))
        .layer(
            TraceLayer::new_for_http().make_span_with(|request: &Request<Body>| {
                let request_id = request
                    .headers()
                    .get("x-request-id")
                    .and_then(|id| id.to_str().ok())
                    .unwrap_or("not-set");
                info_span!(
                    "http.request",
                    method = %request.method(),
                    path = %request.uri().path(),
                    request_id,
                    sentry.name = %format!("{} {}", request.method(), request.uri().path()),
                    sentry.op = "http.server"
                )
            }),
        ))
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok", "service": "tracer-api" }))
}

async fn ready(State(state): State<Arc<AppState>>) -> Result<Json<serde_json::Value>, StatusCode> {
    state
        .content
        .check_dependencies()
        .await
        .map_err(|error| map_error("readiness", error))?;
    Ok(Json(
        serde_json::json!({ "status": "ready", "dependencies": ["postgres", "rustfs"] }),
    ))
}

async fn demo_manifest(
    State(state): State<Arc<AppState>>,
) -> Result<Json<ManifestResponse>, StatusCode> {
    let _timer = state
        .request_duration
        .with_label_values(&["manifest"])
        .start_timer();
    match state.content.manifest("demo-player").await {
        Ok(manifest) => {
            state
                .request_count
                .with_label_values(&["manifest", "success"])
                .inc();
            Ok(Json(manifest.into()))
        }
        Err(error) => {
            state
                .request_count
                .with_label_values(&["manifest", "error"])
                .inc();
            Err(map_error("manifest", error))
        }
    }
}

async fn demo_content(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(content_id): axum::extract::Path<String>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let _timer = state
        .request_duration
        .with_label_values(&["object"])
        .start_timer();
    let range = headers
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok());
    match state.content.content(&content_id, range).await {
        Ok(object) => {
            state
                .request_count
                .with_label_values(&["object", "success"])
                .inc();
            let mut response = Response::builder()
                .status(if object.content_range.is_some() {
                    StatusCode::PARTIAL_CONTENT
                } else {
                    StatusCode::OK
                })
                .header(header::CONTENT_TYPE, "video/mp4")
                .header(header::CACHE_CONTROL, "private, max-age=60")
                .header(header::ACCEPT_RANGES, "bytes");
            if let Some(content_length) = object.content_length {
                response = response.header(header::CONTENT_LENGTH, content_length);
            }
            if let Some(content_range) = object.content_range {
                response = response.header(header::CONTENT_RANGE, content_range);
            }
            response
                .body(Body::from_stream(object.stream))
                .map_err(|error| {
                    error!(error = %error, "could not build streamed content response");
                    StatusCode::INTERNAL_SERVER_ERROR
                })
        }
        Err(error) => {
            state
                .request_count
                .with_label_values(&["object", "error"])
                .inc();
            Err(map_error("object", error))
        }
    }
}

async fn metrics(State(state): State<Arc<AppState>>) -> Result<impl IntoResponse, StatusCode> {
    let encoder = TextEncoder::new();
    let mut buffer = Vec::new();
    encoder
        .encode(&state.registry.gather(), &mut buffer)
        .map_err(|error| {
            error!(error = %error, "could not encode Prometheus metrics");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    let body = String::from_utf8(buffer).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((
        [(
            header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        body,
    ))
}

fn map_error(operation: &'static str, error: ContentError) -> StatusCode {
    match error {
        ContentError::NotFound => StatusCode::NOT_FOUND,
        ContentError::Unavailable => {
            tracing::error!(operation, error = %error, "content operation failed");
            StatusCode::SERVICE_UNAVAILABLE
        }
        ContentError::InvalidMetadata => {
            tracing::error!(operation, error = %error, "content metadata rejected");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}
