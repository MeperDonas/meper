use crossterm::event::KeyEvent;

/// Opaque session identifier.
pub type SessionId = usize;

/// Central dispatch enum — every event in meper flows through one of these variants.
#[derive(Debug, Clone)]
pub enum MeperEvent {
    /// A crossterm key event from the user.
    Key(KeyEvent),
    /// Raw bytes received from a PTY session's stdout.
    PtyOutput(SessionId, Vec<u8>),
    /// The terminal window was resized.
    Resize(u16, u16),
    /// A command produced by the keybinding engine.
    Command(Command),
    /// The event loop should stop.
    Shutdown,
}

/// High-level commands dispatched by the keybinding trie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Spawn a new session inside a fresh ConPTY.
    NewSession,
    /// Quit meper entirely.
    Quit,
}
