use serde::{Deserialize, Serialize};

/// Canonical pane identifier — replaces `SessionId` from Phase 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PaneId(pub usize);

impl std::fmt::Display for PaneId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Type of agent detected in a pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Agent {
    /// An interactive shell (PowerShell, cmd, bash).
    Shell,
    /// A test runner (cargo test, pytest, etc.).
    TestRunner,
    /// A version control operation (git push, git pull).
    Git,
    /// A build tool (cargo build, make, msbuild).
    BuildTool,
    /// Node.js / npm / npx runtime.
    Node,
    /// Python interpreter / pip / poetry.
    Python,
    /// Rust toolchain (cargo, rustc, rustup).
    Rust,
    /// Docker or container runtime.
    Docker,
    /// An SSH session.
    Ssh,
    /// Could not determine the agent type.
    Unknown,
}

/// Runtime state of the agent detected in a pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AgentState {
    /// Agent is waiting for input.
    Idle,
    /// Agent is actively processing work.
    Working,
    /// Agent is waiting on an external resource.
    Blocked,
    /// The last operation produced an error.
    Error,
    /// No agent has been detected yet or detection has not started.
    #[default]
    Unknown,
}

/// Pure-data representation of a single pane — no OS resources, no PTY handles.
///
/// This is intentionally separate from [`super::pane_runtime::PaneRuntime`]
/// so that rendering and tests can work with `PaneState` without touching
/// tokio or the PTY subsystem.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaneState {
    /// Unique identifier for this pane.
    pub id: PaneId,
    /// Human-readable title (from OSC 0/2 or default).
    pub title: String,
    /// The detected agent type, if any.
    pub agent: Option<Agent>,
    /// Current runtime state of the agent.
    pub agent_state: AgentState,
    /// Scrollback buffer of PTY output (raw bytes for agent detection).
    pub scrollback: Vec<u8>,
    /// Clean ANSI-parsed screen text from the vt100 parser.
    /// Updated on every PTY output event; used for rendering.
    pub terminal_screen: String,
    /// Vertical scroll offset for the terminal viewport (default 0).
    pub scroll_offset: usize,
    /// Progress percentage 0–100 from OSC 9;4 sequences.
    pub progress: Option<u8>,
}

impl PaneState {
    /// Create a new pane state with default values.
    pub fn new(id: PaneId, title: impl Into<String>) -> Self {
        Self {
            id,
            title: title.into(),
            agent: None,
            agent_state: AgentState::default(),
            scrollback: Vec::new(),
            terminal_screen: String::new(),
            scroll_offset: 0,
            progress: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pane_state_clone_independence() {
        let mut original = PaneState::new(PaneId(1), "bash");
        original.agent = Some(Agent::Shell);
        original.scrollback = b"hello\n".to_vec();

        let clone = original.clone();
        assert_eq!(clone.id, PaneId(1));
        assert_eq!(clone.title, "bash");
        assert_eq!(clone.agent, Some(Agent::Shell));
        assert_eq!(clone.scrollback, b"hello\n".to_vec());

        // Mutate the clone — original must be untouched.
        let mut clone2 = original.clone();
        clone2.title = "pwsh".into();
        clone2.scrollback.push(b'!');
        assert_eq!(original.title, "bash");
        assert_eq!(original.scrollback.len(), 6);
    }

    #[test]
    fn agent_state_default_is_unknown() {
        assert_eq!(AgentState::default(), AgentState::Unknown);
    }

    #[test]
    fn pane_id_equality() {
        let a = PaneId(42);
        let b = PaneId(42);
        let c = PaneId(99);
        assert_eq!(a, b);
        assert_ne!(a, c);
    }
}
