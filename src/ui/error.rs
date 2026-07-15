use thiserror::Error;

/// Errors originating in the UI / rendering layer.
#[derive(Debug, Error)]
pub enum UiError {
    /// Failed to initialize the terminal (raw mode, alternate screen).
    #[error("terminal init failed: {0}")]
    TerminalInit(#[from] std::io::Error),
    /// A rendering step failed.
    #[error("render failed: {0}")]
    Render(String),
}
