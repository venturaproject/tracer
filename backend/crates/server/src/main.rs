use std::{env, error::Error, sync::Arc};

use sentry::integrations::tracing::{ErrorLayer, SpanLayer};
use tracer_application::ContentService;
use tracer_infrastructure::{PostgresContentManifestRepository, S3ContentObjectStore};
use tracing_subscriber::{EnvFilter, layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error + Send + Sync>> {
    let traces_sample_rate = env::var("SENTRY_TRACES_SAMPLE_RATE")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0.1);
    let mut sentry_options = sentry::ClientOptions::new().traces_sample_rate(traces_sample_rate);
    if let Ok(dsn) = env::var("SENTRY_DSN")
        && !dsn.is_empty()
    {
        sentry_options = sentry_options.dsn(&dsn);
    }
    let sentry_guard = sentry::init(sentry_options);

    tracing_subscriber::registry()
        .with(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "tracer=info,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .with(SpanLayer::new())
        .with(ErrorLayer::new())
        .init();

    let database_url = env::var("DATABASE_URL")?;
    let manifest_repository =
        PostgresContentManifestRepository::connect_and_migrate(&database_url).await?;

    let object_store = S3ContentObjectStore::new(
        &env::var("TRACER_S3_ENDPOINT")?,
        &env::var("TRACER_S3_REGION").unwrap_or_else(|_| "us-east-1".into()),
        &env::var("TRACER_S3_ACCESS_KEY")?,
        &env::var("TRACER_S3_SECRET_KEY")?,
        &env::var("TRACER_S3_BUCKET").unwrap_or_else(|_| "tracer-content".into()),
    );

    let content_service = Arc::new(ContentService::new(
        Arc::new(manifest_repository),
        Arc::new(object_store),
    ));
    let bind = env::var("TRACER_API_BIND").unwrap_or_else(|_| "127.0.0.1:8000".into());
    tracer_server::serve(&bind, content_service).await?;
    drop(sentry_guard);
    Ok(())
}
