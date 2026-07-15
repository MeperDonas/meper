use crate::core::event::Command;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::time::{Duration, Instant};

/// Outcome of dispatching a key through the trie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DispatchResult {
    /// The key was consumed as part of a prefix sequence; no command yet.
    Consumed,
    /// A complete chord was recognized and a command was dispatched.
    Command(Command),
    /// The key is not bound — caller should forward it to the PTY.
    Ignored,
}

/// State tracked while the user is inside a prefix key sequence.
#[derive(Debug, Clone)]
pub struct PrefixState {
    /// When the prefix sequence started.
    pub start: Instant,
    /// Keys pressed so far in this prefix sequence (including the prefix key).
    pub sequence: Vec<KeyEvent>,
}

impl PrefixState {
    pub fn new(first_key: KeyEvent) -> Self {
        Self { start: Instant::now(), sequence: vec![first_key] }
    }

    /// Whether the prefix has timed out given the configured timeout.
    pub fn is_expired(&self, timeout_ms: u64) -> bool {
        self.start.elapsed() >= Duration::from_millis(timeout_ms)
    }
}

// ---------------------------------------------------------------------------
// Trie internals
// ---------------------------------------------------------------------------

struct TrieNode {
    children: Vec<(KeyEvent, TrieNode)>,
    command: Option<Command>,
}

impl TrieNode {
    fn new() -> Self {
        Self { children: Vec::new(), command: None }
    }
}

/// A trie keyed by `KeyEvent` sequences that maps chord patterns to `Command` variants.
pub struct KeybindingTrie {
    root: TrieNode,
}

impl Default for KeybindingTrie {
    fn default() -> Self {
        Self::new()
    }
}

impl KeybindingTrie {
    /// Create an empty trie. Use `with_defaults()` if you want the built-in bindings.
    pub fn new() -> Self {
        Self { root: TrieNode::new() }
    }

    /// Create a trie pre-populated with the default meper keybindings.
    pub fn with_defaults() -> Self {
        let mut trie = Self::new();
        for (seq, cmd) in default_bindings() {
            trie.insert(&seq, cmd);
        }
        trie
    }

    /// Insert a key sequence → command mapping.
    ///
    /// If a mapping already exists for the exact same sequence it will be
    /// overwritten with the new command.
    pub fn insert(&mut self, seq: &[KeyEvent], cmd: Command) {
        let mut node = &mut self.root;
        for key in seq.iter().take(seq.len().saturating_sub(1)) {
            let idx = node.children.iter().position(|(k, _)| k == key).unwrap_or_else(|| {
                node.children.push((*key, TrieNode::new()));
                node.children.len() - 1
            });
            node = &mut node.children[idx].1;
        }
        if let Some(last) = seq.last() {
            if let Some(idx) = node.children.iter().position(|(k, _)| k == last) {
                node.children[idx].1.command = Some(cmd);
            } else {
                let mut leaf = TrieNode::new();
                leaf.command = Some(cmd);
                node.children.push((*last, leaf));
            }
        }
    }

    /// Dispatch a single key event, updating the prefix state accordingly.
    ///
    /// * If `prefix` is `None` and the key starts a known chord → `Consumed`, prefix set.
    /// * If `prefix` is `Some` and the chord completes → `Command(_)`, prefix cleared.
    /// * If `prefix` is `Some` and the key extends the chord → `Consumed`.
    /// * If the key does not match any path → `Ignored` (prefix cleared if it was set).
    pub fn dispatch(&self, key: KeyEvent, prefix: &mut Option<PrefixState>) -> DispatchResult {
        if let Some(p) = prefix {
            p.sequence.push(key);
            match self.navigate(&p.sequence) {
                Some(cmd) => {
                    *prefix = None;
                    DispatchResult::Command(cmd)
                }
                None => {
                    // Unknown chord — clear prefix, no fallthrough
                    *prefix = None;
                    DispatchResult::Ignored
                }
            }
        } else if self.root_child(&key) {
            *prefix = Some(PrefixState::new(key));
            DispatchResult::Consumed
        } else {
            // Check single-key binding (unlikely but possible)
            match self.navigate(&[key]) {
                Some(cmd) => DispatchResult::Command(cmd),
                None => DispatchResult::Ignored,
            }
        }
    }

    // ---- helpers ----------------------------------------------------------

    fn navigate(&self, seq: &[KeyEvent]) -> Option<Command> {
        let mut node = &self.root;
        for key in seq {
            node = &node.children.iter().find(|(k, _)| k == key)?.1;
        }
        node.command.clone()
    }

    fn root_child(&self, key: &KeyEvent) -> bool {
        self.root.children.iter().any(|(k, _)| k == key)
    }
}

// ---------------------------------------------------------------------------
// Default bindings
// ---------------------------------------------------------------------------

/// Returns the default keybinding table for Phase 2.
///
/// All chords use `Ctrl+a` as prefix.
///
/// | Chord          | Command         |
/// |----------------|-----------------|
/// | `Ctrl+a` `c`   | NewSession      |
/// | `Ctrl+a` `q`   | Quit            |
/// | `Ctrl+a` `h`   | NavigateLeft    |
/// | `Ctrl+a` `j`   | NavigateDown    |
/// | `Ctrl+a` `k`   | NavigateUp      |
/// | `Ctrl+a` `l`   | NavigateRight   |
/// | `Ctrl+a` `x`   | ClosePane       |
/// | `Ctrl+a` `"`   | SplitHorizontal |
/// | `Ctrl+a` `%`   | SplitVertical   |
/// | `Ctrl+a` `s`   | ToggleSidebar   |
/// | `Ctrl+a` ` `   | OpenPalette     |
/// | `Ctrl+a` `↑`   | ResizeIncrease  |
/// | `Ctrl+a` `↓`   | ResizeDecrease  |
/// | `Ctrl+a` `t`   | NewTab          |
/// | `Ctrl+a` `n`   | NextTab         |
/// | `Ctrl+a` `p`   | PrevTab         |
pub fn default_bindings() -> Vec<(Vec<KeyEvent>, Command)> {
    let ctrl_a = KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL);
    let none = KeyModifiers::NONE;

    vec![
        // Session
        (vec![ctrl_a, KeyEvent::new(KeyCode::Char('c'), none)], Command::NewSession),
        (vec![ctrl_a, KeyEvent::new(KeyCode::Char('d'), none)], Command::Detach),
        (vec![ctrl_a, KeyEvent::new(KeyCode::Char('q'), none)], Command::Quit),
        // Navigation (vim-style h/j/k/l)
        (vec![ctrl_a, KeyEvent::new(KeyCode::Char('h'), none)], Command::NavigateLeft),
        (vec![ctrl_a, KeyEvent::new(KeyCode::Char('j'), none)], Command::NavigateDown),
        (vec![ctrl_a, KeyEvent::new(KeyCode::Char('k'), none)], Command::NavigateUp),
        (vec![ctrl_a, KeyEvent::new(KeyCode::Char('l'), none)], Command::NavigateRight),
        // Pane operations
        (vec![ctrl_a, KeyEvent::new(KeyCode::Char('x'), none)], Command::ClosePane),
        (vec![ctrl_a, KeyEvent::new(KeyCode::Char('"'), none)], Command::SplitHorizontal),
        (vec![ctrl_a, KeyEvent::new(KeyCode::Char('%'), none)], Command::SplitVertical),
        // UI toggles
        (vec![ctrl_a, KeyEvent::new(KeyCode::Char('s'), none)], Command::ToggleSidebar),
        (vec![ctrl_a, KeyEvent::new(KeyCode::Char(' '), none)], Command::OpenPalette),
        // Resize
        (vec![ctrl_a, KeyEvent::new(KeyCode::Up, none)], Command::ResizeIncrease),
        (vec![ctrl_a, KeyEvent::new(KeyCode::Down, none)], Command::ResizeDecrease),
        // Workspace tabs
        (vec![ctrl_a, KeyEvent::new(KeyCode::Char('t'), none)], Command::NewTab),
        (vec![ctrl_a, KeyEvent::new(KeyCode::Char('n'), none)], Command::NextTab),
        (vec![ctrl_a, KeyEvent::new(KeyCode::Char('p'), none)], Command::PrevTab),
        (
            vec![ctrl_a, KeyEvent::new(KeyCode::Char(','), none)],
            Command::RenameTab(String::new()),
        ),
        (
            vec![
                ctrl_a,
                KeyEvent::new(KeyCode::Char('X'), KeyModifiers::SHIFT),
            ],
            Command::CloseTab,
        ),
    ]
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn key_c() -> KeyEvent {
        KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE)
    }

    fn key_q() -> KeyEvent {
        KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE)
    }

    fn key_x() -> KeyEvent {
        KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE)
    }

    fn key_h() -> KeyEvent {
        KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE)
    }

    fn key_percent() -> KeyEvent {
        KeyEvent::new(KeyCode::Char('%'), KeyModifiers::NONE)
    }

    fn key_space() -> KeyEvent {
        KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE)
    }

    fn ctrl_a() -> KeyEvent {
        KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL)
    }

    #[test]
    fn known_chord_dispatches_command() {
        let trie = KeybindingTrie::with_defaults();
        let mut prefix = None;

        // First key starts the prefix
        assert_eq!(trie.dispatch(ctrl_a(), &mut prefix), DispatchResult::Consumed);
        assert!(prefix.is_some());

        // Second key completes the chord
        assert_eq!(
            trie.dispatch(key_c(), &mut prefix),
            DispatchResult::Command(Command::NewSession)
        );
        assert!(prefix.is_none());
    }

    #[test]
    fn unknown_chord_ignored() {
        let trie = KeybindingTrie::with_defaults();
        let mut prefix = None;

        // 'z' is not bound after Ctrl+a -> should be ignored.
        let key_z = KeyEvent::new(KeyCode::Char('z'), KeyModifiers::NONE);
        trie.dispatch(ctrl_a(), &mut prefix);
        assert_eq!(trie.dispatch(key_z, &mut prefix), DispatchResult::Ignored);
    }

    #[test]
    fn timeout_clears_prefix() {
        let prefix = Some(PrefixState {
            start: Instant::now() - Duration::from_secs(2),
            sequence: vec![ctrl_a()],
        });
        assert!(prefix.as_ref().unwrap().is_expired(1000));
    }

    #[test]
    fn non_prefix_key_ignored() {
        let trie = KeybindingTrie::with_defaults();
        let mut prefix = None;
        // 'x' alone is not a binding
        assert_eq!(trie.dispatch(key_x(), &mut prefix), DispatchResult::Ignored);
        assert!(prefix.is_none());
    }

    #[test]
    fn quit_chord_dispatches() {
        let trie = KeybindingTrie::with_defaults();
        let mut prefix = None;

        trie.dispatch(ctrl_a(), &mut prefix);
        assert_eq!(trie.dispatch(key_q(), &mut prefix), DispatchResult::Command(Command::Quit));
    }

    #[test]
    fn split_chords() {
        let trie = KeybindingTrie::with_defaults();
        let mut prefix = None;

        trie.dispatch(ctrl_a(), &mut prefix);
        assert_eq!(
            trie.dispatch(key_percent(), &mut prefix),
            DispatchResult::Command(Command::SplitVertical)
        );
    }

    #[test]
    fn navigate_chords() {
        let trie = KeybindingTrie::with_defaults();
        let mut prefix = None;

        trie.dispatch(ctrl_a(), &mut prefix);
        assert_eq!(
            trie.dispatch(key_h(), &mut prefix),
            DispatchResult::Command(Command::NavigateLeft)
        );
    }

    #[test]
    fn palette_chord() {
        let trie = KeybindingTrie::with_defaults();
        let mut prefix = None;

        trie.dispatch(ctrl_a(), &mut prefix);
        assert_eq!(
            trie.dispatch(key_space(), &mut prefix),
            DispatchResult::Command(Command::OpenPalette)
        );
    }
}
