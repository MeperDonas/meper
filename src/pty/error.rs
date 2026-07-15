use thiserror::Error;

/// Errors that can occur during PTY lifecycle (spawn, I/O, child exit).
#[derive(Debug, Error)]
pub enum PtyError {
    /// PTY or child process could not be spawned.
    #[error("pty spawn failed: {0}")]
    Spawn(String),
    /// I/O error on the PTY master file descriptor.
    #[error("pty i/o error: {0}")]
    Io(#[from] std::io::Error),
    /// The child process exited unexpectedly.
    #[error("pty child process exited")]
    ChildExited,
}
