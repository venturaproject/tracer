//! Tipos e invariantes puros del dominio Tracer.

pub mod content;

/// Identidad estable de un club en el plano central.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ClubId(pub uuid::Uuid);

impl ClubId {
    pub fn new() -> Self {
        Self(uuid::Uuid::new_v4())
    }
}

impl Default for ClubId {
    fn default() -> Self {
        Self::new()
    }
}
