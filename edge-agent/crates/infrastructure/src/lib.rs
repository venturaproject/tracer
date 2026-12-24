//! SQLite adapters for Edge Agent state.

use async_trait::async_trait;
use std::str::FromStr;
use tracer_edge_application::{AgentRepositoryError, AgentStateRepository};
use tracer_edge_domain::AgentMode;

use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SqliteAgentStateError {
    #[error("could not connect to the Edge Agent database")]
    Connection(#[source] sqlx::Error),
    #[error("could not initialize the Edge Agent database")]
    Initialization(#[source] sqlx::Error),
}

#[derive(Clone)]
pub struct SqliteAgentStateRepository {
    pool: SqlitePool,
}

impl SqliteAgentStateRepository {
    pub async fn connect(url: &str) -> Result<Self, SqliteAgentStateError> {
        let options = SqliteConnectOptions::from_str(url)
            .map_err(SqliteAgentStateError::Connection)?
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal);
        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(options)
            .await
            .map_err(SqliteAgentStateError::Connection)?;

        sqlx::query(
            "CREATE TABLE IF NOT EXISTS agent_state (
                key TEXT PRIMARY KEY NOT NULL,
                value TEXT NOT NULL
            )",
        )
        .execute(&pool)
        .await
        .map_err(SqliteAgentStateError::Initialization)?;

        sqlx::query(
            "INSERT INTO agent_state (key, value)
             VALUES ('mode', 'observe')
             ON CONFLICT(key) DO NOTHING",
        )
        .execute(&pool)
        .await
        .map_err(SqliteAgentStateError::Initialization)?;

        Ok(Self { pool })
    }

    pub async fn check_connection(&self) -> Result<(), AgentRepositoryError> {
        sqlx::query_scalar::<_, i64>("SELECT 1")
            .fetch_one(&self.pool)
            .await
            .map(|_| ())
            .map_err(|_| AgentRepositoryError::Unavailable)
    }
}

#[async_trait]
impl AgentStateRepository for SqliteAgentStateRepository {
    async fn current_mode(&self) -> Result<AgentMode, AgentRepositoryError> {
        let value =
            sqlx::query_scalar::<_, String>("SELECT value FROM agent_state WHERE key = 'mode'")
                .fetch_one(&self.pool)
                .await
                .map_err(|_| AgentRepositoryError::Unavailable)?;

        AgentMode::parse(&value).ok_or(AgentRepositoryError::InvalidMode)
    }
}

#[cfg(test)]
mod tests {
    use super::SqliteAgentStateRepository;
    use tracer_edge_application::AgentStateRepository;
    use tracer_edge_domain::AgentMode;

    #[tokio::test]
    async fn initializes_and_reads_persistent_observation_mode() {
        let repository = SqliteAgentStateRepository::connect("sqlite::memory:")
            .await
            .expect("database should initialize");

        assert_eq!(
            repository
                .current_mode()
                .await
                .expect("mode should be readable"),
            AgentMode::Observe
        );
        repository
            .check_connection()
            .await
            .expect("database should be ready");
    }
}
