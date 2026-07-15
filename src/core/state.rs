use crate::config::MeperConfig;
use crate::core::keybinding::{DispatchResult, KeybindingTrie, PrefixState};
use crate::core::pane_state::{AgentState, PaneId, PaneState};
use crate::core::pane_tree::PaneTree;
use crate::core::session_manager::SessionManager;
use serde::Serialize;

/// Central application state shared between the event loop and render loop
/// via `Arc<tokio::sync::RwLock<AppState>>`.
#[derive(Serialize)]
pub struct AppState {
    /// Loaded user configuration.
    pub config: MeperConfig,
    /// Runtime sessions — owns PTY handles and I/O channels per pane.
    #[serde(skip)]
    pub sessions: SessionManager,
    /// Binary tree of pane splits — governs layout geometry and navigation.
    #[serde(skip)]
    pub pane_tree: PaneTree,
    /// Pure-data pane states, keyed by PaneId. Always kept in sync with `pane_tree`.
    pub panes: Vec<PaneState>,
    /// The keybinding trie with built-in and user-defined chords.
    #[serde(skip)]
    pub trie: KeybindingTrie,
    /// Active prefix state (Some while inside a key chord).
    #[serde(skip)]
    pub prefix: Option<PrefixState>,
    /// Whether the sidebar overlay is visible.
    pub sidebar_visible: bool,
    /// Whether the command palette modal is open.
    pub palette_open: bool,
    /// Search query string for the command palette.
    pub palette_query: String,
    /// Currently selected index in the palette results list.
    pub palette_selected: usize,
    /// Set to true to signal the event loop to shut down.
    pub quit_requested: bool,
    /// Whether the client has lost connection to the server.
    pub disconnected: bool,
}

impl AppState {
    pub fn new(config: MeperConfig) -> Self {
        Self {
            config,
            sessions: SessionManager::new(),
            // Placeholder — real tree is created when first pane spawns.
            pane_tree: PaneTree::new(PaneId(0)),
            panes: Vec::new(),
            trie: KeybindingTrie::with_defaults(),
            prefix: None,
            sidebar_visible: false,
            palette_open: false,
            palette_query: String::new(),
            palette_selected: 0,
            quit_requested: false,
            disconnected: false,
        }
    }

    /// Dispatch a key through the trie, updating internal prefix state.
    pub fn dispatch_key(&mut self, key: crossterm::event::KeyEvent) -> DispatchResult {
        self.trie.dispatch(key, &mut self.prefix)
    }

    /// The currently focused pane ID (delegates to PaneTree).
    pub fn active_pane(&self) -> Option<PaneId> {
        if self.panes.is_empty() { None } else { Some(self.pane_tree.active()) }
    }

    /// Set the currently focused pane.
    pub fn set_active_pane(&mut self, id: PaneId) {
        self.pane_tree.set_active(id);
    }

    /// Add a new `PaneState` and register it in the tree.
    /// If this is the first pane, replaces the tree entirely.
    pub fn add_pane(&mut self, pane: PaneState) {
        let id = pane.id;
        if self.panes.is_empty() {
            self.pane_tree = PaneTree::new(id);
        }
        self.panes.push(pane);
    }

    /// Remove a pane by ID from both the tree and the data vec.
    /// Returns `true` if it was found.
    pub fn remove_pane(&mut self, id: PaneId) -> bool {
        if let Some(pos) = self.panes.iter().position(|p| p.id == id) {
            self.panes.remove(pos);
            let new_focus = self.pane_tree.close(id);
            if new_focus.is_none() {
                // Tree is empty.
                self.panes.clear();
            }
            true
        } else {
            false
        }
    }

    /// Split the pane at `target_id` in the given direction.
    /// Returns the new PaneId if the split was successful.
    pub fn split_pane(
        &mut self,
        target_id: PaneId,
        direction: crate::core::pane_tree::Direction,
    ) -> Option<PaneId> {
        let shell = self.config.shell.clone();
        match self.sessions.spawn_inner(&shell) {
            Ok(new_id) => {
                let new_pane = PaneState::new(new_id, shell);
                // Tell the tree about the split (it generates its own ID, but
                // we use the SessionManager-generated one which matches the PTY).
                // For tree split, we need to use our PaneId. Override:
                self.pane_tree.split_specific(target_id, direction, new_id);
                self.panes.push(new_pane);
                Some(new_id)
            }
            Err(e) => {
                tracing::error!("failed to spawn split pane: {e}");
                None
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

    /// Get the active `PaneState` if one is set.
    pub fn active_pane_state(&self) -> Option<&PaneState> {
        self.active_pane().and_then(|id| self.pane(id))
    }

    /// Get the active `PaneState` mutably if one is set.
    pub fn active_pane_state_mut(&mut self) -> Option<&mut PaneState> {
        self.active_pane().and_then(|id| self.pane_mut(id))
    }

    /// Append PTY output bytes to a pane's scrollback buffer.
    pub fn append_output(&mut self, pane_id: PaneId, data: &[u8]) {
        if let Some(pane) = self.pane_mut(pane_id) {
            pane.scrollback.extend_from_slice(data);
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
        }
    }

    /// Update agent detection state for a pane.
    pub fn set_agent_state(
        &mut self,
        pane_id: PaneId,
        agent: crate::core::pane_state::Agent,
        state: AgentState,
    ) {
        if let Some(pane) = self.pane_mut(pane_id) {
            pane.agent = Some(agent);
            pane.agent_state = state;
        }
    }
}
