//! Client-side state projection — a render-only, Clone-able snapshot
//! of server state with no PTY handles or tokio task join handles.
//!
//! The client receives RPC events from the server and applies them to
//! this local mirror. Rendering reads from `ClientState` directly.

use crate::core::pane_state::{AgentState, PaneId, PaneState};
use crate::core::pane_tree::PaneTree;
use crate::core::workspace::Workspace;
use serde::{Deserialize, Serialize};

/// Render-only projection of server state for the TUI client.
///
/// Mirrors the subset of `AppState` relevant for rendering: workspace tabs,
/// pane layout, scrollback, agent status, and UI flags. Contains no OS resources.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientState {
    /// All workspace tabs (pane groups).
    pub workspaces: Vec<Workspace>,
    /// Index of the currently active workspace.
    pub active_workspace: usize,
    /// Pane data (scrollback, agent, title, etc.) — kept in sync with active workspace.
    pub panes: Vec<PaneState>,
    /// Layout tree for pane geometry — kept in sync with active workspace.
    #[serde(skip)]
    pub pane_tree: PaneTree,
    /// Which pane has focus.
    pub active_pane: Option<PaneId>,
    /// Whether the sidebar overlay is visible.
    pub sidebar_visible: bool,
    /// Whether the command palette modal is open.
    pub palette_open: bool,
    /// Search query for the command palette.
    pub palette_query: String,
    /// Selected index in palette results.
    pub palette_selected: usize,
    /// Whether the client is currently connected to the server.
    pub connected: bool,
}

impl Default for ClientState {
    fn default() -> Self {
        Self {
            workspaces: Vec::new(),
            active_workspace: 0,
            panes: Vec::new(),
            pane_tree: PaneTree::new(PaneId(0)),
            active_pane: None,
            sidebar_visible: false,
            palette_open: false,
            palette_query: String::new(),
            palette_selected: 0,
            connected: false,
        }
    }
}

impl ClientState {
    /// Create a new disconnected client state.
    pub fn new() -> Self {
        Self { connected: false, ..Default::default() }
    }

    /// Apply a server event to this local mirror.
    ///
    /// Returns `true` if the state was modified (render needed).
    pub fn apply_event(&mut self, event: &RpcEvent) -> bool {
        match event {
            RpcEvent::PaneOutput { pane_id, data } => {
                if let Some(pane) = self.pane_mut(PaneId(*pane_id)) {
                    pane.scrollback.extend_from_slice(data.as_bytes());
                    // Clamp scrollback size.
                    if pane.scrollback.len() > 100_000 {
                        let excess = pane.scrollback.len() - 100_000;
                        let new_start = pane
                            .scrollback
                            .iter()
                            .position(|&b| b == b'\n')
                            .map(|pos| pos + 1)
                            .unwrap_or(excess);
                        if new_start > 0 && new_start < pane.scrollback.len() {
                            pane.scrollback.drain(..new_start);
                        }
                    }
                    return true;
                }
                false
            }
            RpcEvent::PaneDied { pane_id } => {
                self.remove_pane(PaneId(*pane_id));
                true
            }
            RpcEvent::AgentStateChanged { pane_id, agent, agent_state } => {
                if let Some(pane) = self.pane_mut(PaneId(*pane_id)) {
                    pane.agent = Some(parse_agent(agent));
                    pane.agent_state = parse_agent_state(agent_state);
                    return true;
                }
                false
            }
            RpcEvent::ServerShutdown { .. } => {
                self.connected = false;
                true
            }
            RpcEvent::StateSnapshot { panes, active_pane } => {
                self.panes = panes.clone();
                self.active_pane = Some(PaneId(*active_pane));
                // Rebuild pane tree.
                if panes.is_empty() {
                    self.pane_tree = PaneTree::new(PaneId(0));
                } else {
                    self.pane_tree = PaneTree::new(panes[0].id);
                }
                self.connected = true;
                true
            }
        }
    }

    /// Find a pane by ID (mutable reference).
    pub fn pane_mut(&mut self, id: PaneId) -> Option<&mut PaneState> {
        self.panes.iter_mut().find(|p| p.id == id)
    }

    /// Find a pane by ID (immutable reference).
    pub fn pane(&self, id: PaneId) -> Option<&PaneState> {
        self.panes.iter().find(|p| p.id == id)
    }

    /// Remove a pane by ID.
    pub fn remove_pane(&mut self, id: PaneId) -> bool {
        if let Some(pos) = self.panes.iter().position(|p| p.id == id) {
            self.panes.remove(pos);
            if self.panes.is_empty() {
                self.pane_tree = PaneTree::new(PaneId(0));
                self.active_pane = None;
            }
            true
        } else {
            false
        }
    }

    /// Get the active pane state (immutable).
    pub fn active_pane_state(&self) -> Option<&PaneState> {
        self.active_pane.and_then(|id| self.pane(id))
    }
}

// ---------------------------------------------------------------------------
// RPC Event types (what the client receives from the server)
// ---------------------------------------------------------------------------

/// Events pushed from server to client.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "method", content = "params", rename_all = "snake_case")]
pub enum RpcEvent {
    /// PTY output for a pane.
    #[serde(rename = "pane.output")]
    PaneOutput { pane_id: usize, data: String },
    /// A pane's PTY process exited.
    #[serde(rename = "pane.died")]
    PaneDied { pane_id: usize },
    /// Agent detection state changed.
    #[serde(rename = "agent.state_changed")]
    AgentStateChanged { pane_id: usize, agent: String, agent_state: String },
    /// Server is shutting down.
    #[serde(rename = "server.shutdown")]
    ServerShutdown { reason: String },
    /// Full state snapshot sent on initial connect.
    #[serde(rename = "state.snapshot")]
    StateSnapshot { panes: Vec<PaneState>, active_pane: usize },
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn parse_agent(s: &str) -> crate::core::pane_state::Agent {
    match s {
        "Shell" => crate::core::pane_state::Agent::Shell,
        "TestRunner" => crate::core::pane_state::Agent::TestRunner,
        "Git" => crate::core::pane_state::Agent::Git,
        "BuildTool" => crate::core::pane_state::Agent::BuildTool,
        "Node" => crate::core::pane_state::Agent::Node,
        "Python" => crate::core::pane_state::Agent::Python,
        "Rust" => crate::core::pane_state::Agent::Rust,
        "Docker" => crate::core::pane_state::Agent::Docker,
        "Ssh" => crate::core::pane_state::Agent::Ssh,
        _ => crate::core::pane_state::Agent::Unknown,
    }
}

fn parse_agent_state(s: &str) -> AgentState {
    match s {
        "Idle" => AgentState::Idle,
        "Working" => AgentState::Working,
        "Blocked" => AgentState::Blocked,
        "Error" => AgentState::Error,
        _ => AgentState::Unknown,
    }
}
