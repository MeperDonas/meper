use crate::core::pane_state::{PaneId, PaneState};
use crate::core::pane_tree::PaneTree;
use serde::{Deserialize, Serialize};

/// A workspace is a collection of panes grouped into one logical tab.
///
/// Each workspace owns its own pane tree and pane states, isolating
/// layouts between tabs. Methods mirror the original AppState pane
/// methods so delegation is transparent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    /// Unique workspace identifier.
    pub id: usize,
    /// Display name shown in the tab bar.
    pub name: String,
    /// Binary tree of pane splits — governs layout geometry.
    #[serde(skip)]
    pub pane_tree: PaneTree,
    /// Pure-data pane states, keyed by PaneId.
    pub panes: Vec<PaneState>,
    /// The currently focused pane in this workspace.
    pub active_pane: Option<PaneId>,
}

impl Workspace {
    /// Create a new workspace with a placeholder pane tree.
    ///
    /// The first call to `add_pane` will replace the placeholder
    /// with the real tree rooted at that pane's ID.
    pub fn new(id: usize, name: String, first_pane_id: PaneId) -> Self {
        Self {
            id,
            name,
            pane_tree: PaneTree::new(first_pane_id),
            panes: Vec::new(),
            active_pane: None,
        }
    }

    /// The currently focused pane ID (delegates to PaneTree).
    pub fn active_pane_id(&self) -> Option<PaneId> {
        if self.panes.is_empty() {
            None
        } else {
            Some(self.pane_tree.active())
        }
    }

    /// Set the currently focused pane.
    pub fn set_active_pane(&mut self, id: PaneId) {
        self.pane_tree.set_active(id);
        if self.panes.iter().any(|p| p.id == id) {
            self.active_pane = Some(id);
        }
    }

    /// Add a new `PaneState` and register it in the tree.
    /// If this is the first pane, replaces the tree entirely.
    pub fn add_pane(&mut self, pane: PaneState) {
        let id = pane.id;
        if self.panes.is_empty() {
            self.pane_tree = PaneTree::new(id);
        }
        self.panes.push(pane);
        self.active_pane = Some(id);
    }

    /// Remove a pane by ID from both the tree and the data vec.
    /// Returns `true` if it was found.
    pub fn remove_pane(&mut self, id: PaneId) -> bool {
        if let Some(pos) = self.panes.iter().position(|p| p.id == id) {
            self.panes.remove(pos);
            let new_focus = self.pane_tree.close(id);
            if new_focus.is_none() {
                self.panes.clear();
                self.active_pane = None;
            } else {
                self.active_pane = new_focus;
            }
            true
        } else {
            false
        }
    }

    /// Find a pane by ID (immutable reference).
    pub fn pane(&self, id: PaneId) -> Option<&PaneState> {
        self.panes.iter().find(|p| p.id == id)
    }

    /// Find a pane by ID (mutable reference).
    pub fn pane_mut(&mut self, id: PaneId) -> Option<&mut PaneState> {
        self.panes.iter_mut().find(|p| p.id == id)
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
}
