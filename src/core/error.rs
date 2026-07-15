use crate::core::event::SessionId;
use thiserror::Error;

/// Errors originating in the core layer (session management, event dispatch).
#[derive(Debug, Error)]
pub enum CoreError {
    /// Requested session does not exist.
    #[error("session not found: {0}")]
    SessionNotFound(SessionId),
    /// A command could not be executed in the current state.
    #[error("invalid command")]
    InvalidCommand,
}
