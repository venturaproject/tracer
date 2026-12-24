//! Domain types for the club-side Edge Agent.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AgentMode {
    Observe,
}

impl AgentMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Observe => "observe",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "observe" => Some(Self::Observe),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AgentStatus {
    pub mode: AgentMode,
}
