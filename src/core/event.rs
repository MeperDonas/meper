use crate::core::pane_state::PaneId;
use crossterm::event::KeyEvent;

// Re-export PaneId so existing code doesn't break on the import path.
// The canonical definition lives in `pane_state.rs`.

/// Central dispatch enum — every event in meper flows through one of these variants.
#[derive(Debug, Clone)]
pub enum MeperEvent {
    /// A crossterm key event from the user.
    Key(KeyEvent),
    /// Raw bytes received from a PTY session's stdout.
    PtyOutput(PaneId, Vec<u8>),
    /// The terminal window was resized.
    Resize(u16, u16),
    /// A command produced by the keybinding engine.
    Command(Command),
    /// A pane split was requested (direction + target pane).
    PaneSplit(PaneId, Direction),
    /// A pane should be closed.
    PaneClose(PaneId),
    /// Focus moved to a different pane.
    PaneFocus(PaneId),
    /// Agent detection produced a state change for a pane.
    AgentStateChange(PaneId, crate::core::pane_state::Agent, crate::core::pane_state::AgentState),
    /// Toggle the sidebar overlay.
    SidebarToggle,
    /// Toggle the command palette modal.
    CommandPaletteToggle,
    /// An action was selected from the palette.
    CommandPaletteSelect(Command),
    /// Resize the active pane in a given direction.
    ResizePane(Direction),
    /// The event loop should stop.
    Shutdown,
}

/// Split direction for pane tree operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Horizontal,
    Vertical,
}

/// High-level commands dispatched by the keybinding trie or palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Split the focused pane horizontally (Ctrl+a ").
    SplitHorizontal,
    /// Split the focused pane vertically (Ctrl+a %).
    SplitVertical,
    /// Close the focused pane (Ctrl+a x).
    ClosePane,
    /// Navigate focus up (Ctrl+a k).
    NavigateUp,
    /// Navigate focus down (Ctrl+a j).
    NavigateDown,
    /// Navigate focus left (Ctrl+a h).
    NavigateLeft,
    /// Navigate focus right (Ctrl+a l).
    NavigateRight,
    /// Toggle the sidebar (Ctrl+a s).
    ToggleSidebar,
    /// Open the command palette (Ctrl+a Space).
    OpenPalette,
    /// Increase the active pane size.
    ResizeIncrease,
    /// Decrease the active pane size.
    ResizeDecrease,
    /// Spawn a new session inside a fresh ConPTY.
    NewSession,
    /// Quit meper entirely.
    Quit,
}
