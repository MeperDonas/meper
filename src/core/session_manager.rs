use crate::config::MeperConfig;
use crate::core::error::CoreError;
use crate::core::pane_runtime::PaneRuntime;
use crate::core::pane_state::PaneId;
use crate::pty::session::{PtySession};
use std::collections::HashMap;
use tokio::sync::mpsc::UnboundedReceiver;
use crate::pty::session::PtyEvent;

/// Manages the lifecycle and runtime resources of all panes.
///
/// Owns [`PaneRuntime`] instances which in turn own PTY sessions,
/// I/O channels, and detection task handles. When a pane is closed,
/// dropping its runtime releases all OS resources.
pub struct SessionManager(HashMap<PaneId, PaneRuntime>);

impl Default for SessionManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionManager {
    pub fn new() -> Self {
        Self(HashMap::new())
    }

    /// Spawn a new PTY session running the configured shell.
    /// Returns the pane ID on success.
    pub fn spawn(&mut self, config: &MeperConfig) -> Result<PaneId, CoreError> {
        self.spawn_inner(&config.shell)
    }

    /// Spawn a session with an explicit shell string.
    pub fn spawn_inner(&mut self, shell: &str) -> Result<PaneId, CoreError> {
        let pty_handle =
            PtySession::spawn(shell).map_err(|_| CoreError::InvalidCommand)?;
        let id = PaneId(pty_handle.id);
        let runtime = PaneRuntime::new(pty_handle, None);
        self.0.insert(id, runtime);
        Ok(id)
    }

    /// Forward raw bytes to the PTY stdin of a specific pane.
    pub fn forward_input(&mut self, id: PaneId, data: Vec<u8>) -> Result<(), CoreError> {
        let runtime = self.0.get(&id).ok_or(CoreError::SessionNotFound(id))?;
        runtime.forward_input(data)
    }

    /// Update the PTY dimensions for a specific pane (triggered on terminal resize).
    pub fn resize(&mut self, id: PaneId, rows: u16, cols: u16) -> Result<(), CoreError> {
        let runtime = self.0.get(&id).ok_or(CoreError::SessionNotFound(id))?;
        runtime.resize(rows, cols)
    }

    /// Take the event receiver out of a pane's PTY session.
    ///
    /// After this call the runtime no longer owns a receiver — the caller
    /// (typically the event loop) manages it directly. Returns `None` if
    /// the pane ID is unknown or the receiver was already taken.
    pub fn take_event_rx(&mut self, id: PaneId) -> Option<UnboundedReceiver<PtyEvent>> {
        self.0.get_mut(&id)?.take_event_rx()
    }

    /// Kill and remove a pane, releasing all OS resources.
    pub fn kill(&mut self, id: PaneId) -> Result<(), CoreError> {
        let runtime = self.0.remove(&id).ok_or(CoreError::SessionNotFound(id))?;
        runtime.kill();
        Ok(())
    }

    /// Check if a pane exists.
    pub fn contains(&self, id: PaneId) -> bool {
        self.0.contains_key(&id)
    }

    /// Number of active panes.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether there are no active panes.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Return all active pane IDs.
    pub fn list_ids(&self) -> Vec<PaneId> {
        self.0.keys().copied().collect()
    }

    /// Feed raw PTY output bytes through the terminal parser for a pane.
    /// Returns the clean screen contents from the parser.
    pub fn process_pty_output(&mut self, id: PaneId, data: &[u8]) -> Option<String> {
        let runtime = self.0.get_mut(&id)?;
        Some(runtime.process_output(data))
    }
}
