use async_trait::async_trait;
use aws_sdk_s3::{
    Client,
    config::{BehaviorVersion, Credentials, Region},
};
use futures_util::StreamExt;
use sqlx::{PgPool, Row, postgres::PgPoolOptions};
use tokio_util::io::ReaderStream;
use tracer_application::{
    ContentError, ContentManifestRepository, ContentObject, ContentObjectStore,
};
use tracer_domain::content::ContentManifest;
use tracing::instrument;

#[derive(Clone)]
pub struct PostgresContentManifestRepository {
    pool: PgPool,
}

impl PostgresContentManifestRepository {
    #[instrument(skip(database_url), fields(db.system = "postgresql"))]
    pub async fn connect_and_migrate(database_url: &str) -> Result<Self, sqlx::Error> {
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .connect(database_url)
            .await?;
        sqlx::migrate!("../../migrations").run(&pool).await?;
        Ok(Self { pool })
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}

#[async_trait]
impl ContentManifestRepository for PostgresContentManifestRepository {
    #[instrument(skip(self), fields(content_id = %id, db.system = "postgresql"))]
    async fn get(&self, id: &str) -> Result<ContentManifest, ContentError> {
        let row = sqlx::query(
            "SELECT content_id, version, title, object_key, sha256, size_bytes, license
             FROM content_manifests
             WHERE content_id = $1
             ORDER BY version DESC
             LIMIT 1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| {
            tracing::error!(error = %error, "manifest database query failed");
            ContentError::Unavailable
        })?
        .ok_or(ContentError::NotFound)?;

        Ok(ContentManifest {
            id: row
                .try_get("content_id")
                .map_err(|_| ContentError::Unavailable)?,
            version: row
                .try_get("version")
                .map_err(|_| ContentError::Unavailable)?,
            title: row
                .try_get("title")
                .map_err(|_| ContentError::Unavailable)?,
            object_key: row
                .try_get("object_key")
                .map_err(|_| ContentError::Unavailable)?,
            sha256: row
                .try_get("sha256")
                .map_err(|_| ContentError::Unavailable)?,
            size_bytes: row
                .try_get("size_bytes")
                .map_err(|_| ContentError::Unavailable)?,
            license: row
                .try_get("license")
                .map_err(|_| ContentError::Unavailable)?,
        })
    }

    #[instrument(skip(self), fields(db.system = "postgresql"))]
    async fn check_connection(&self) -> Result<(), ContentError> {
        sqlx::query_scalar::<_, i32>("SELECT 1")
            .fetch_one(&self.pool)
            .await
            .map(|_| ())
            .map_err(|error| {
                tracing::error!(error = %error, "PostgreSQL readiness check failed");
                ContentError::Unavailable
            })
    }
}

#[derive(Clone)]
pub struct S3ContentObjectStore {
    client: Client,
    bucket: String,
}

impl S3ContentObjectStore {
    pub fn new(
        endpoint: &str,
        region: &str,
        access_key: &str,
        secret_key: &str,
        bucket: &str,
    ) -> Self {
        let config = aws_sdk_s3::Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new(region.to_owned()))
            .endpoint_url(endpoint)
            .credentials_provider(Credentials::new(
                access_key,
                secret_key,
                None,
                None,
                "tracer-local",
            ))
            .force_path_style(true)
            .build();

        Self {
            client: Client::from_conf(config),
            bucket: bucket.to_owned(),
        }
    }
}

#[async_trait]
impl ContentObjectStore for S3ContentObjectStore {
    #[instrument(skip(self), fields(object_store = "s3", content.object_key = %object_key))]
    async fn open(
        &self,
        object_key: &str,
        range: Option<&str>,
    ) -> Result<ContentObject, ContentError> {
        let mut request = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(object_key);
        if let Some(range) = range {
            request = request.range(range);
        }
        let object = request.send().await.map_err(|error| {
            tracing::error!(error = %error, "content object retrieval failed");
            ContentError::Unavailable
        })?;

        let stream = ReaderStream::new(object.body.into_async_read()).map(|chunk| {
            chunk.map_err(|error| {
                tracing::error!(error = %error, "content object stream failed");
                ContentError::Unavailable
            })
        });
        Ok(ContentObject {
            stream: Box::pin(stream),
            content_length: object.content_length,
            content_range: object.content_range,
        })
    }

    #[instrument(skip(self), fields(object_store = "s3"))]
    async fn check_connection(&self) -> Result<(), ContentError> {
        self.client
            .head_bucket()
            .bucket(&self.bucket)
            .send()
            .await
            .map(|_| ())
            .map_err(|error| {
                tracing::error!(error = %error, "S3 readiness check failed");
                ContentError::Unavailable
            })
    }
}
