use crate::config::MeperConfig;
use crate::core::event::SessionId;
use crate::core::keybinding::{DispatchResult, KeybindingTrie, PrefixState};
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
    /// Accumulated PTY output for the active session (rendered by TerminalPane).
    pub output_buffer: Vec<u8>,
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
            output_buffer: Vec::new(),
            quit_requested: false,
        }
    }

    /// Dispatch a key through the trie, updating internal prefix state.
    pub fn dispatch_key(&mut self, key: crossterm::event::KeyEvent) -> DispatchResult {
        self.trie.dispatch(key, &mut self.prefix)
    }

    /// Spawn a new session using the configured shell.
    pub fn spawn_session(&mut self) -> Result<SessionId, crate::core::error::CoreError> {
        let shell = self.config.shell.clone();
        self.sessions.spawn_inner(&shell)
    }
}
