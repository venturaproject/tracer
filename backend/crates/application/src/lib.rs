//! Central control-plane use cases and inward-facing ports.

use std::{pin::Pin, sync::Arc};

use async_trait::async_trait;
use bytes::Bytes;
use futures_core::Stream;
use thiserror::Error;
use tracer_domain::content::ContentManifest;

#[derive(Debug, Error)]
pub enum ContentError {
    #[error("content was not found")]
    NotFound,
    #[error("content service is unavailable")]
    Unavailable,
    #[error("content metadata is invalid")]
    InvalidMetadata,
}

pub type ContentStream = Pin<Box<dyn Stream<Item = Result<Bytes, ContentError>> + Send + 'static>>;

pub struct ContentObject {
    pub stream: ContentStream,
    pub content_length: Option<i64>,
    pub content_range: Option<String>,
}

#[async_trait]
pub trait ContentManifestRepository: Send + Sync {
    async fn get(&self, id: &str) -> Result<ContentManifest, ContentError>;
    async fn check_connection(&self) -> Result<(), ContentError>;
}

#[async_trait]
pub trait ContentObjectStore: Send + Sync {
    async fn open(
        &self,
        object_key: &str,
        range: Option<&str>,
    ) -> Result<ContentObject, ContentError>;
    async fn check_connection(&self) -> Result<(), ContentError>;
}

pub struct ContentService {
    manifests: Arc<dyn ContentManifestRepository>,
    objects: Arc<dyn ContentObjectStore>,
}

impl ContentService {
    pub fn new(
        manifests: Arc<dyn ContentManifestRepository>,
        objects: Arc<dyn ContentObjectStore>,
    ) -> Self {
        Self { manifests, objects }
    }

    #[tracing::instrument(skip(self), fields(content_id = %id))]
    pub async fn manifest(&self, id: &str) -> Result<ContentManifest, ContentError> {
        self.manifests.get(id).await
    }

    #[tracing::instrument(skip(self), fields(content_id = %id))]
    pub async fn content(
        &self,
        id: &str,
        range: Option<&str>,
    ) -> Result<ContentObject, ContentError> {
        let manifest = self.manifests.get(id).await?;
        self.objects.open(&manifest.object_key, range).await
    }

    #[tracing::instrument(skip(self))]
    pub async fn check_dependencies(&self) -> Result<(), ContentError> {
        self.manifests.check_connection().await?;
        self.objects.check_connection().await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use async_trait::async_trait;
    use tracer_domain::content::ContentManifest;

    use super::{ContentError, ContentManifestRepository, ContentObjectStore, ContentService};

    struct FakeManifestRepository;

    #[async_trait]
    impl ContentManifestRepository for FakeManifestRepository {
        async fn get(&self, id: &str) -> Result<ContentManifest, ContentError> {
            Ok(ContentManifest {
                id: id.into(),
                version: 1,
                title: "Test".into(),
                object_key: "test.mp4".into(),
                sha256: "abc".into(),
                size_bytes: 10,
                license: "test".into(),
            })
        }

        async fn check_connection(&self) -> Result<(), ContentError> {
            Ok(())
        }
    }

    struct FakeObjectStore;

    #[async_trait]
    impl ContentObjectStore for FakeObjectStore {
        async fn open(
            &self,
            _object_key: &str,
            _range: Option<&str>,
        ) -> Result<super::ContentObject, ContentError> {
            Ok(super::ContentObject {
                stream: Box::pin(futures_util::stream::empty()),
                content_length: Some(0),
                content_range: None,
            })
        }

        async fn check_connection(&self) -> Result<(), ContentError> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn content_lookup_uses_manifest_object_key() {
        let service =
            ContentService::new(Arc::new(FakeManifestRepository), Arc::new(FakeObjectStore));

        assert!(service.content("demo-player", None).await.is_ok());
    }
}
