//! Edge Agent use cases and inward-facing ports.

use async_trait::async_trait;
use thiserror::Error;
use tracer_edge_domain::{AgentMode, AgentStatus};

#[derive(Debug, Error)]
pub enum AgentRepositoryError {
    #[error("agent state is unavailable")]
    Unavailable,
    #[error("agent state contains an unsupported mode")]
    InvalidMode,
}

#[async_trait]
pub trait AgentStateRepository: Send + Sync {
    async fn current_mode(&self) -> Result<AgentMode, AgentRepositoryError>;
}

pub struct GetAgentStatus<R> {
    repository: R,
}

impl<R> GetAgentStatus<R>
where
    R: AgentStateRepository,
{
    pub fn new(repository: R) -> Self {
        Self { repository }
    }

    pub async fn execute(&self) -> Result<AgentStatus, AgentRepositoryError> {
        let mode = self.repository.current_mode().await?;
        Ok(AgentStatus { mode })
    }
}

#[cfg(test)]
mod tests {
    use super::{AgentRepositoryError, AgentStateRepository, GetAgentStatus};
    use async_trait::async_trait;
    use tracer_edge_domain::AgentMode;

    struct InMemoryState {
        mode: AgentMode,
    }

    #[async_trait]
    impl AgentStateRepository for InMemoryState {
        async fn current_mode(&self) -> Result<AgentMode, AgentRepositoryError> {
            Ok(self.mode)
        }
    }

    #[tokio::test]
    async fn status_use_case_returns_the_current_domain_mode() {
        let use_case = GetAgentStatus::new(InMemoryState {
            mode: AgentMode::Observe,
        });

        let status = use_case
            .execute()
            .await
            .expect("status should be available");

        assert_eq!(status.mode, AgentMode::Observe);
    }
}
