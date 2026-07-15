use crate::config::MeperConfig;
use crate::core::error::CoreError;
use crate::core::event::SessionId;
use crate::pty::session::{PtyCommand, PtyHandle, PtySession};
use std::collections::HashMap;
use tokio::sync::mpsc::UnboundedReceiver;
use crate::pty::session::PtyEvent;

/// Manages the lifecycle and command interface of PTY sessions.
pub struct SessionManager(HashMap<SessionId, PtyHandle>);

impl SessionManager {
    pub fn new() -> Self {
        Self(HashMap::new())
    }

    /// Spawn a new PTY session running the configured shell.
    /// Returns the session ID on success.
    pub fn spawn(&mut self, config: &MeperConfig) -> Result<SessionId, CoreError> {
        self.spawn_inner(&config.shell)
    }

    /// Spawn a session with an explicit shell string (to resolve borrow conflicts).
    pub fn spawn_inner(&mut self, shell: &str) -> Result<SessionId, CoreError> {
        let handle =
            PtySession::spawn(shell).map_err(|_| CoreError::InvalidCommand)?;
        let id = handle.id;
        self.0.insert(id, handle);
        Ok(id)
    }

    /// Forward raw bytes to the PTY master (stdin of the child process).
    pub fn forward_input(&mut self, id: SessionId, data: Vec<u8>) -> Result<(), CoreError> {
        let handle = self.0.get(&id).ok_or(CoreError::SessionNotFound(id))?;
        handle
            .cmd_tx
            .send(PtyCommand::Write(data))
            .map_err(|_| CoreError::SessionNotFound(id))
    }

    /// Update the PTY dimensions (triggered on terminal resize).
    pub fn resize(&mut self, id: SessionId, rows: u16, cols: u16) -> Result<(), CoreError> {
        let handle = self.0.get(&id).ok_or(CoreError::SessionNotFound(id))?;
        handle
            .cmd_tx
            .send(PtyCommand::Resize { rows, cols })
            .map_err(|_| CoreError::SessionNotFound(id))
    }

    /// Take the event receiver out of a session handle.
    ///
    /// After this call the handle no longer owns a receiver — the caller
    /// (typically the event loop) manages it directly. Returns `None` if
    /// the session ID is unknown or the receiver was already taken.
    pub fn take_event_rx(&mut self, id: SessionId) -> Option<UnboundedReceiver<PtyEvent>> {
        self.0.get_mut(&id)?.take_event_rx()
    }

    /// Kill a session and remove it from the manager.
    pub fn kill(&mut self, id: SessionId) -> Result<(), CoreError> {
        let handle = self.0.remove(&id).ok_or(CoreError::SessionNotFound(id))?;
        let _ = handle.cmd_tx.send(PtyCommand::Kill);
        Ok(())
    }
}
