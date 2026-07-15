use crate::config::MeperConfig;
use crate::core::event::SessionId;
use crate::core::keybinding::{KeybindingTrie, PrefixState};
use crate::core::session_manager::SessionManager;

/// Central application state shared between the event loop and render loop
/// via `Arc<Mutex<AppState>>`.
pub struct AppState {
    /// Loaded user configuration.
    pub config: MeperConfig,
    /// Manages session lifecycle and command forwarding.
    pub sessions: SessionManager,
    /// The keybinding trie with built-in and user-defined chords.
    pub trie: KeybindingTrie,
    /// Active prefix state (Some while inside a key chord).
    pub prefix: Option<PrefixState>,
    /// The currently focused session ID.
    pub active_session: Option<SessionId>,
    /// Set to true to signal the event loop to shut down.
    pub quit_requested: bool,
}

impl AppState {
    pub fn new(config: MeperConfig) -> Self {
        Self {
            config,
            sessions: SessionManager::new(),
            trie: KeybindingTrie::with_defaults(),
            prefix: None,
            active_session: None,
            quit_requested: false,
        }
    }
}
