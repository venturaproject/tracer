//! PostgreSQL and S3 adapters for the central control plane.

pub mod content;

pub use content::{PostgresContentManifestRepository, S3ContentObjectStore};
