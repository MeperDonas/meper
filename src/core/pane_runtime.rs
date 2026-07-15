use crate::core::pane_state::PaneId;
use crate::pty::session::{PtyCommand, PtyHandle};
use tokio::sync::mpsc::UnboundedReceiver;
use crate::pty::session::PtyEvent;

/// Runtime resources owned by a single pane — PTY master, I/O channels,
/// terminal emulator, and background task handles.
///
/// When a pane is closed, dropping its [`PaneRuntime`] implicitly drops
/// the PTY command sender and the child process will be cleaned up.
pub struct PaneRuntime {
    /// The PTY session handle (command channel + event receiver slot).
    pub pty: PtyHandle,
    /// PID of the child process spawned inside the PTY.
    pub child_pid: Option<u32>,
    /// Abort handle for the background agent-detection task.
    ///
    /// Dropping this handle cancels the detection task. `None` until
    /// the task is spawned (Phase 2C).
    pub detection_handle: Option<tokio::task::AbortHandle>,
    /// ANSI/VT100 terminal emulator. Parses raw PTY output into a
    /// clean screen grid with attributes.
    pub terminal_parser: vt100::Parser,
}

impl PaneRuntime {
    /// Create a new runtime from an already-spawned PTY handle.
    /// `child_pid` should be populated when the platform API provides it.
    pub fn new(pty: PtyHandle, child_pid: Option<u32>) -> Self {
        // Terminal parser: 80×24 initial size, 1000 lines of scrollback.
        let parser = vt100::Parser::new(24, 80, 1000);
        Self {
            pty,
            child_pid,
            detection_handle: None,
            terminal_parser: parser,
        }
    }

    /// Feed PTY output bytes into the terminal parser and return the
    /// current screen contents as clean text.
    pub fn process_output(&mut self, data: &[u8]) -> String {
        self.terminal_parser.process(data);
        self.terminal_parser.screen().contents()
    }

    /// Convenience: get the pane ID from the underlying PTY handle.
    pub fn id(&self) -> PaneId {
        PaneId(self.pty.id)
    }

    /// Forward input bytes to the PTY stdin.
    pub fn forward_input(&self, data: Vec<u8>) -> Result<(), crate::core::error::CoreError> {
        self.pty
            .cmd_tx
            .send(PtyCommand::Write(data))
            .map_err(|_| crate::core::error::CoreError::SessionNotFound(self.id()))
    }

    /// Resize the PTY terminal dimensions.
    pub fn resize(&self, rows: u16, cols: u16) -> Result<(), crate::core::error::CoreError> {
        self.pty
            .cmd_tx
            .send(PtyCommand::Resize { rows, cols })
            .map_err(|_| crate::core::error::CoreError::SessionNotFound(self.id()))
    }

    /// Take the event receiver out of the PTY handle.
    pub fn take_event_rx(&mut self) -> Option<UnboundedReceiver<PtyEvent>> {
        self.pty.take_event_rx()
    }

    /// Kill the PTY session immediately and cancel the detection task.
    pub fn kill(&self) {
        if let Some(ref handle) = self.detection_handle {
            handle.abort();
        }
        let _ = self.pty.cmd_tx.send(PtyCommand::Kill);
    }
}
