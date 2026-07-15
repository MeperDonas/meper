use crate::config::MeperConfig;
use crate::core::keybinding::{DispatchResult, KeybindingTrie, PrefixState};
use crate::core::pane_state::{AgentState, PaneId, PaneState};
use crate::core::pane_tree::PaneTree;
use crate::core::session_manager::SessionManager;
use crate::core::workspace::Workspace;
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
    /// All workspace tabs. Always at least one.
    pub workspaces: Vec<Workspace>,
    /// Index into `workspaces` for the currently active tab.
    pub active_workspace: usize,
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
            workspaces: vec![Workspace::new(0, "meper".into(), PaneId(0))],
            active_workspace: 0,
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

    /// Reference to the currently active workspace.
    pub fn active_workspace(&self) -> &Workspace {
        &self.workspaces[self.active_workspace]
    }

    /// Mutable reference to the currently active workspace.
    pub fn active_workspace_mut(&mut self) -> &mut Workspace {
        &mut self.workspaces[self.active_workspace]
    }

    // ---- workspace-level accessors (for rendering and navigation) ----------

    /// Number of workspaces.
    pub fn workspace_count(&self) -> usize {
        self.workspaces.len()
    }

    /// Number of panes in the active workspace.
    pub fn pane_count(&self) -> usize {
        self.active_workspace().panes.len()
    }

    /// Slice of all pane states in the active workspace.
    pub fn panes(&self) -> &[PaneState] {
        &self.active_workspace().panes
    }

    /// Reference to the pane tree of the active workspace.
    pub fn pane_tree(&self) -> &PaneTree {
        &self.active_workspace().pane_tree
    }

    /// Mutable reference to the pane tree of the active workspace.
    pub fn pane_tree_mut(&mut self) -> &mut PaneTree {
        &mut self.active_workspace_mut().pane_tree
    }

    /// Dispatch a key through the trie, updating internal prefix state.
    pub fn dispatch_key(&mut self, key: crossterm::event::KeyEvent) -> DispatchResult {
        self.trie.dispatch(key, &mut self.prefix)
    }

    // ---- pane delegation methods (delegate to active workspace) ------------

    /// The currently focused pane ID (delegates to active workspace).
    pub fn active_pane(&self) -> Option<PaneId> {
        self.active_workspace().active_pane_id()
    }

    /// Set the currently focused pane.
    pub fn set_active_pane(&mut self, id: PaneId) {
        self.active_workspace_mut().set_active_pane(id);
    }

    /// Add a new `PaneState` and register it in the tree.
    /// If this is the first pane, replaces the tree entirely.
    pub fn add_pane(&mut self, pane: PaneState) {
        self.active_workspace_mut().add_pane(pane);
    }

    /// Remove a pane by ID from both the tree and the data vec.
    /// Returns `true` if it was found.
    pub fn remove_pane(&mut self, id: PaneId) -> bool {
        self.active_workspace_mut().remove_pane(id)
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
                let ws = self.active_workspace_mut();
                ws.pane_tree.split_specific(target_id, direction, new_id);
                ws.panes.push(new_pane);
                ws.active_pane = Some(new_id);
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
        self.active_workspace_mut().pane_mut(id)
    }

    /// Find a pane by ID (immutable reference).
    pub fn pane(&self, id: PaneId) -> Option<&PaneState> {
        self.active_workspace().pane(id)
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
        self.active_workspace_mut().append_output(pane_id, data);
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
