use crate::config::MeperConfig;
use crate::core::keybinding::{DispatchResult, KeybindingTrie, PrefixState};
use crate::core::pane_state::{AgentState, PaneId, PaneState};
use crate::core::session_manager::SessionManager;

/// Central application state shared between the event loop and render loop
/// via `Arc<Mutex<AppState>>`.
///
/// `pane_tree` holds pure data (no OS resources, no PTY handles, no tokio
/// channels). All runtime resources live in `sessions` (which owns
/// `PaneRuntime` instances per pane).
pub struct AppState {
    /// Loaded user configuration.
    pub config: MeperConfig,
    /// Runtime sessions — owns PTY handles and I/O channels per pane.
    pub sessions: SessionManager,
    /// Binary tree of pane splits and their data.
    pub pane_tree: Vec<PaneState>,
    /// The keybinding trie with built-in and user-defined chords.
    pub trie: KeybindingTrie,
    /// Active prefix state (Some while inside a key chord).
    pub prefix: Option<PrefixState>,
    /// The currently focused pane ID.
    pub active_pane: Option<PaneId>,
    /// Whether the sidebar overlay is visible.
    pub sidebar_visible: bool,
    /// Whether the command palette modal is open.
    pub palette_open: bool,
    /// Set to true to signal the event loop to shut down.
    pub quit_requested: bool,
    /// Counter for generating unique pane IDs.
    next_pane_id: usize,
}

impl AppState {
    pub fn new(config: MeperConfig) -> Self {
        Self {
            config,
            sessions: SessionManager::new(),
            pane_tree: Vec::new(),
            trie: KeybindingTrie::with_defaults(),
            prefix: None,
            active_pane: None,
            sidebar_visible: false,
            palette_open: false,
            quit_requested: false,
            next_pane_id: 0,
        }
    }

    /// Dispatch a key through the trie, updating internal prefix state.
    pub fn dispatch_key(&mut self, key: crossterm::event::KeyEvent) -> DispatchResult {
        self.trie.dispatch(key, &mut self.prefix)
    }

    /// Allocate a new unique `PaneId`.
    pub fn next_pane_id(&mut self) -> PaneId {
        let id = PaneId(self.next_pane_id);
        self.next_pane_id += 1;
        id
    }

    /// Add a new `PaneState` to the tree.
    pub fn add_pane(&mut self, pane: PaneState) {
        self.pane_tree.push(pane);
    }

    /// Remove a pane by ID from the tree. Returns `true` if it was found.
    pub fn remove_pane(&mut self, id: PaneId) -> bool {
        if let Some(pos) = self.pane_tree.iter().position(|p| p.id == id) {
            self.pane_tree.remove(pos);
            // If the removed pane was active, select the first remaining one.
            if self.active_pane == Some(id) {
                self.active_pane = self.pane_tree.first().map(|p| p.id);
            }
            true
        } else {
            false
        }
    }

    /// Find a pane by ID (mutable reference).
    pub fn pane_mut(&mut self, id: PaneId) -> Option<&mut PaneState> {
        self.pane_tree.iter_mut().find(|p| p.id == id)
    }

    /// Find a pane by ID (immutable reference).    
    pub fn pane(&self, id: PaneId) -> Option<&PaneState> {
        self.pane_tree.iter().find(|p| p.id == id)
    }

    /// Get the active `PaneState` if one is set.
    pub fn active_pane_state(&self) -> Option<&PaneState> {
        self.active_pane.and_then(|id| self.pane(id))
    }

    /// Get the active `PaneState` mutably if one is set.
    pub fn active_pane_state_mut(&mut self) -> Option<&mut PaneState> {
        self.active_pane.and_then(|id| self.pane_mut(id))
    }

    /// Append PTY output bytes to a pane's scrollback buffer.
    /// Caps the buffer at ~100 KB to prevent unbounded growth.
    pub fn append_output(&mut self, pane_id: PaneId, data: &[u8]) {
        if let Some(pane) = self.pane_mut(pane_id) {
            pane.scrollback.extend_from_slice(data);
            // Keep the buffer from growing unbounded (scrollback limit).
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
