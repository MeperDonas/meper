use crate::core::pane_state::PaneId;
use thiserror::Error;

/// Errors originating in the core layer (session management, event dispatch).
#[derive(Debug, Error)]
pub enum CoreError {
    /// Requested pane does not exist.
    #[error("pane not found: {0}")]
    SessionNotFound(PaneId),
    /// A command could not be executed in the current state.
    #[error("invalid command")]
    InvalidCommand,
}
