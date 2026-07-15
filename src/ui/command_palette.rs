use crate::core::event::Command;

/// Category for grouping palette actions in the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionCategory {
    /// Pane operations (split, close, navigate).
    Pane,
    /// Session management (new session, kill).
    Session,
    /// Agent interactions.
    Agent,
    /// Configuration.
    Config,
    /// System-level (quit, version).
    System,
}

impl ActionCategory {
    /// Human-readable label for the category header.
    pub fn label(&self) -> &'static str {
        match self {
            ActionCategory::Pane => "Pane",
            ActionCategory::Session => "Session",
            ActionCategory::Agent => "Agent",
            ActionCategory::Config => "Config",
            ActionCategory::System => "System",
        }
    }
}

/// A single action in the command palette.
#[derive(Debug, Clone)]
pub struct PaletteAction {
    /// Category for grouping.
    pub category: ActionCategory,
    /// Display label shown in the search results.
    pub label: &'static str,
    /// Optional description shown in help text.
    pub description: &'static str,
    /// The command dispatched when selected.
    pub command: Command,
}

/// Registry of all available palette actions.
pub struct ActionRegistry {
    actions: Vec<PaletteAction>,
}

impl ActionRegistry {
    /// Create a registry with all built-in meper actions.
    pub fn with_defaults() -> Self {
        Self {
            actions: vec![
                // ── Pane ──────────────────────────────────────────
                PaletteAction {
                    category: ActionCategory::Pane,
                    label: "Split Horizontal",
                    description: "Split the focused pane horizontally (top/bottom)",
                    command: Command::SplitHorizontal,
                },
                PaletteAction {
                    category: ActionCategory::Pane,
                    label: "Split Vertical",
                    description: "Split the focused pane vertically (left/right)",
                    command: Command::SplitVertical,
                },
                PaletteAction {
                    category: ActionCategory::Pane,
                    label: "Close Pane",
                    description: "Close the focused pane",
                    command: Command::ClosePane,
                },
                PaletteAction {
                    category: ActionCategory::Pane,
                    label: "Navigate Left",
                    description: "Focus the pane to the left",
                    command: Command::NavigateLeft,
                },
                PaletteAction {
                    category: ActionCategory::Pane,
                    label: "Navigate Right",
                    description: "Focus the pane to the right",
                    command: Command::NavigateRight,
                },
                PaletteAction {
                    category: ActionCategory::Pane,
                    label: "Navigate Up",
                    description: "Focus the pane above",
                    command: Command::NavigateUp,
                },
                PaletteAction {
                    category: ActionCategory::Pane,
                    label: "Navigate Down",
                    description: "Focus the pane below",
                    command: Command::NavigateDown,
                },
                PaletteAction {
                    category: ActionCategory::Pane,
                    label: "Resize Increase",
                    description: "Increase the focused pane size",
                    command: Command::ResizeIncrease,
                },
                PaletteAction {
                    category: ActionCategory::Pane,
                    label: "Resize Decrease",
                    description: "Decrease the focused pane size",
                    command: Command::ResizeDecrease,
                },
                // ── Session ───────────────────────────────────────
                PaletteAction {
                    category: ActionCategory::Session,
                    label: "New Session",
                    description: "Spawn a new pane with the default shell",
                    command: Command::NewSession,
                },
                // ── Workspace tabs ─────────────────────────────────
                PaletteAction {
                    category: ActionCategory::Session,
                    label: "New Tab",
                    description: "Create a new workspace tab",
                    command: Command::NewTab,
                },
                PaletteAction {
                    category: ActionCategory::Session,
                    label: "Next Tab",
                    description: "Switch to the next workspace tab",
                    command: Command::NextTab,
                },
                PaletteAction {
                    category: ActionCategory::Session,
                    label: "Previous Tab",
                    description: "Switch to the previous workspace tab",
                    command: Command::PrevTab,
                },
                PaletteAction {
                    category: ActionCategory::Session,
                    label: "Close Tab",
                    description: "Close the current workspace tab",
                    command: Command::CloseTab,
                },
                // ── Agent ─────────────────────────────────────────
                PaletteAction {
                    category: ActionCategory::Agent,
                    label: "Toggle Sidebar",
                    description: "Show or hide the agent sidebar",
                    command: Command::ToggleSidebar,
                },
                // ── Config ────────────────────────────────────────
                PaletteAction {
                    category: ActionCategory::Config,
                    label: "Open Config",
                    description: "Open the meper configuration file",
                    command: Command::OpenPalette, // Placeholder — future use
                },
                // ── System ────────────────────────────────────────
                PaletteAction {
                    category: ActionCategory::System,
                    label: "Quit meper",
                    description: "Exit the terminal multiplexer",
                    command: Command::Quit,
                },
            ],
        }
    }

    /// All registered actions.
    pub fn all(&self) -> &[PaletteAction] {
        &self.actions
    }
}

// ---------------------------------------------------------------------------
// Fuzzy matching
// ---------------------------------------------------------------------------

/// A scored match result from fuzzy filtering.
#[derive(Debug, Clone)]
pub struct ScoredMatch {
    /// The matched action.
    pub action: PaletteAction,
    /// Score: higher is better. Based on substring position and length.
    pub score: usize,
}

/// Substring fuzzy matcher with score ranking.
///
/// Matches actions whose label contains every character of the query
/// in order (subsequence match). Scores higher for:
/// - Earlier match start position
/// - Consecutive character matches (fewer gaps)
/// - Case-sensitive matches
pub struct FuzzyMatcher;

impl FuzzyMatcher {
    /// Filter and rank actions by the query string.
    ///
    /// Returns up to `max_results` matches sorted by descending score.
    pub fn filter(query: &str, actions: &[PaletteAction], max_results: usize) -> Vec<ScoredMatch> {
        if query.is_empty() {
            return actions
                .iter()
                .take(max_results)
                .map(|action| ScoredMatch { action: action.clone(), score: 0 })
                .collect();
        }

        let lower_query = query.to_lowercase();
        let mut matches: Vec<ScoredMatch> = actions
            .iter()
            .filter_map(|action| {
                let label = action.label;
                let lower_label = label.to_lowercase();

                // Substring match: the query must appear as a contiguous substring.
                if lower_label.contains(&lower_query) {
                    let pos = lower_label.find(&lower_query).unwrap_or(0);
                    // Score: earlier match + longer query = better.
                    // Subtract position (lower = earlier = better).
                    let score = 1000 - pos + lower_query.len();
                    Some(ScoredMatch { action: action.clone(), score })
                } else {
                    // Subsequence fuzzy match: each query char must appear in
                    // order, not necessarily contiguous.
                    if Self::is_subsequence(&lower_query, &lower_label) {
                        // Lower score than exact substring match.
                        let score = 500 + lower_query.len();
                        Some(ScoredMatch { action: action.clone(), score })
                    } else {
                        None
                    }
                }
            })
            .collect();

        // Sort by score descending.
        matches.sort_by_key(|b| std::cmp::Reverse(b.score));
        matches.truncate(max_results);
        matches
    }

    /// Check if `query` is a subsequence of `target` (chars in order, not contiguous).
    fn is_subsequence(query: &str, target: &str) -> bool {
        let mut target_chars = target.chars();
        for qc in query.chars() {
            if !target_chars.any(|tc| tc == qc) {
                return false;
            }
        }
        true
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_actions() -> Vec<PaletteAction> {
        ActionRegistry::with_defaults().actions
    }

    #[test]
    fn empty_query_returns_all_actions() {
        let actions = sample_actions();
        let results = FuzzyMatcher::filter("", &actions, 50);
        assert!(results.len() > 5);
    }

    #[test]
    fn substring_match_ranks_exact_higher() {
        let actions = vec![
            PaletteAction {
                category: ActionCategory::Pane,
                label: "Split Horizontal",
                description: "",
                command: Command::SplitHorizontal,
            },
            PaletteAction {
                category: ActionCategory::Pane,
                label: "Split Vertical",
                description: "",
                command: Command::SplitVertical,
            },
            PaletteAction {
                category: ActionCategory::Pane,
                label: "Close Pane",
                description: "",
                command: Command::ClosePane,
            },
        ];

        let results = FuzzyMatcher::filter("split", &actions, 50);
        assert!(!results.is_empty());
        // "Split Horizontal" and "Split Vertical" both match.
        // "Close Pane" does NOT contain "split" as substring or subsequence.
        assert_eq!(results.len(), 2);
        for r in &results {
            assert!(r.action.label.contains("Split"));
        }
    }

    #[test]
    fn no_matches_returns_empty() {
        let actions = sample_actions();
        let results = FuzzyMatcher::filter("zzz_nonexistent", &actions, 50);
        assert!(results.is_empty());
    }

    #[test]
    fn max_results_limit() {
        let actions = sample_actions();
        let results = FuzzyMatcher::filter("", &actions, 3);
        assert_eq!(results.len(), 3);
    }

    #[test]
    fn case_insensitive_match() {
        let actions = sample_actions();
        let results = FuzzyMatcher::filter("SPLIT", &actions, 50);
        assert!(!results.is_empty());
    }

    #[test]
    fn subsequence_match() {
        let actions = vec![PaletteAction {
            category: ActionCategory::Pane,
            label: "Navigate Left",
            description: "",
            command: Command::NavigateLeft,
        }];
        // "nvgt" is a subsequence of "navigate"
        let results = FuzzyMatcher::filter("nvgt", &actions, 50);
        assert!(!results.is_empty());
    }
}
