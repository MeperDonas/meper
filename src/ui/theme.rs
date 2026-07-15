use ratatui::style::{Color, Modifier, Style};
use serde::{Deserialize, Serialize};

/// Theme configuration for the meper UI.
///
/// Colors are hex strings in `#RRGGBB` format. All fields have sensible
/// defaults (Tokyo Night dark palette).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Theme {
    /// Color palette.
    #[serde(default)]
    pub palette: ThemePalette,
    /// Typography settings.
    #[serde(default)]
    pub typography: Typography,
}

/// Accent color palette with semantic colors — Tokyo Night theme.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemePalette {
    /// Background color (default: Tokyo Night #1a1b26).
    #[serde(default = "default_bg")]
    pub bg: String,
    /// Foreground / text color (default: #c0caf5).
    #[serde(default = "default_fg")]
    pub fg: String,
    /// Primary accent (default: #7aa2f7).
    #[serde(default = "default_primary")]
    pub accent_primary: String,
    /// Secondary accent (default: #bb9af7).
    #[serde(default = "default_secondary")]
    pub accent_secondary: String,
    /// Error indicator (default: #f7768e).
    #[serde(default = "default_error")]
    pub error: String,
    /// Warning indicator (default: #e0af68).
    #[serde(default = "default_warning")]
    pub warning: String,
    /// Success indicator (default: #9ece6a).
    #[serde(default = "default_success")]
    pub success: String,
    /// Pane border color (default: #3b4261).
    #[serde(default = "default_border")]
    pub border: String,
    /// Focused pane border (default: #7aa2f7).
    #[serde(default = "default_border_focused")]
    pub border_focused: String,
    /// Active tab background (default: #7aa2f7).
    #[serde(default = "default_tab_active_bg")]
    pub tab_active_bg: String,
    /// Inactive tab background (default: #1a1b26).
    #[serde(default = "default_tab_inactive_bg")]
    pub tab_inactive_bg: String,
    /// Status bar background (default: #16161e).
    #[serde(default = "default_status_bar_bg")]
    pub status_bar_bg: String,
    /// Sidebar background (default: #16161e).
    #[serde(default = "default_sidebar_bg")]
    pub sidebar_bg: String,
}

/// Typography settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Typography {
    /// Bold font weight for titles (default: true).
    #[serde(default = "default_true")]
    pub titles_bold: bool,
}

// Default values for serde — Tokyo Night palette.
fn default_bg() -> String {
    "#1a1b26".into()
}
fn default_fg() -> String {
    "#c0caf5".into()
}
fn default_primary() -> String {
    "#7aa2f7".into()
}
fn default_secondary() -> String {
    "#bb9af7".into()
}
fn default_error() -> String {
    "#f7768e".into()
}
fn default_warning() -> String {
    "#e0af68".into()
}
fn default_success() -> String {
    "#9ece6a".into()
}
fn default_border() -> String {
    "#3b4261".into()
}
fn default_border_focused() -> String {
    "#7aa2f7".into()
}
fn default_tab_active_bg() -> String {
    "#7aa2f7".into()
}
fn default_tab_inactive_bg() -> String {
    "#1a1b26".into()
}
fn default_status_bar_bg() -> String {
    "#16161e".into()
}
fn default_sidebar_bg() -> String {
    "#16161e".into()
}
fn default_true() -> bool {
    true
}

impl Default for ThemePalette {
    fn default() -> Self {
        Self {
            bg: default_bg(),
            fg: default_fg(),
            accent_primary: default_primary(),
            accent_secondary: default_secondary(),
            error: default_error(),
            warning: default_warning(),
            success: default_success(),
            border: default_border(),
            border_focused: default_border_focused(),
            tab_active_bg: default_tab_active_bg(),
            tab_inactive_bg: default_tab_inactive_bg(),
            status_bar_bg: default_status_bar_bg(),
            sidebar_bg: default_sidebar_bg(),
        }
    }
}

impl Default for Typography {
    fn default() -> Self {
        Self { titles_bold: default_true() }
    }
}

impl Theme {
    /// Create a new theme with all defaults (Tokyo Night dark).
    pub fn new() -> Self {
        Self::default()
    }

    /// Parse a hex color string like `#RRGGBB` into a ratatui `Color`.
    /// Returns `None` if the format is invalid.
    pub fn parse_hex(hex: &str) -> Option<Color> {
        if hex.len() != 7 || !hex.starts_with('#') {
            return None;
        }
        let r = u8::from_str_radix(&hex[1..3], 16).ok()?;
        let g = u8::from_str_radix(&hex[3..5], 16).ok()?;
        let b = u8::from_str_radix(&hex[5..7], 16).ok()?;
        Some(Color::Rgb(r, g, b))
    }

    /// Convenience: parse a palette color with fallback to gray.
    pub fn color(hex: &str) -> Color {
        Self::parse_hex(hex).unwrap_or(Color::Gray)
    }

    // ---- Style factories ---------------------------------------------------

    /// Base style for the terminal background.
    pub fn base_style(&self) -> Style {
        Style::default().bg(Self::color(&self.palette.bg)).fg(Self::color(&self.palette.fg))
    }

    /// Style for the status bar.
    pub fn status_style(&self) -> Style {
        Style::default()
            .bg(Self::color(&self.palette.status_bar_bg))
            .fg(Self::color(&self.palette.fg))
    }

    /// Style for the focused pane border.
    pub fn focused_border_style(&self) -> Style {
        Style::default().fg(Self::color(&self.palette.border_focused))
    }

    /// Style for unfocused pane borders.
    pub fn dim_border_style(&self) -> Style {
        Style::default().fg(Self::color(&self.palette.border))
    }

    /// Style for error text.
    pub fn error_style(&self) -> Style {
        Style::default().fg(Self::color(&self.palette.error)).add_modifier(Modifier::BOLD)
    }

    /// Style for warning text.
    pub fn warning_style(&self) -> Style {
        Style::default().fg(Self::color(&self.palette.warning))
    }

    /// Style for success indicators.
    pub fn success_style(&self) -> Style {
        Style::default().fg(Self::color(&self.palette.success))
    }

    /// Style for the primary accent (active elements).
    pub fn accent_style(&self) -> Style {
        Style::default().fg(Self::color(&self.palette.accent_primary))
    }

    /// Style for the command palette modal background.
    pub fn modal_bg_style(&self) -> Style {
        Style::default().bg(Color::Rgb(40, 40, 50))
    }

    /// Active tab background style.
    pub fn tab_active_style(&self) -> Style {
        Style::default()
            .bg(Self::color(&self.palette.tab_active_bg))
            .fg(Self::color(&self.palette.bg))
    }

    /// Inactive tab style.
    pub fn tab_inactive_style(&self) -> Style {
        Style::default()
            .bg(Self::color(&self.palette.tab_inactive_bg))
            .fg(Self::color(&self.palette.fg))
    }

    /// Sidebar background style.
    pub fn sidebar_style(&self) -> Style {
        Style::default().bg(Self::color(&self.palette.sidebar_bg))
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_valid_hex() {
        assert_eq!(Theme::parse_hex("#ff0000"), Some(Color::Rgb(255, 0, 0)));
        assert_eq!(Theme::parse_hex("#00ff00"), Some(Color::Rgb(0, 255, 0)));
        assert_eq!(Theme::parse_hex("#1a1b26"), Some(Color::Rgb(26, 27, 38)));
    }

    #[test]
    fn parse_invalid_hex() {
        assert_eq!(Theme::parse_hex("ff0000"), None); // Missing #
        assert_eq!(Theme::parse_hex("#ff00"), None); // Too short
        assert_eq!(Theme::parse_hex("#gg0000"), None); // Invalid hex
        assert_eq!(Theme::parse_hex(""), None);
    }

    #[test]
    fn default_theme_has_all_colors() {
        let theme = Theme::default();
        assert!(Theme::parse_hex(&theme.palette.bg).is_some());
        assert!(Theme::parse_hex(&theme.palette.fg).is_some());
        assert!(Theme::parse_hex(&theme.palette.accent_primary).is_some());
        assert!(Theme::parse_hex(&theme.palette.error).is_some());
        assert!(Theme::parse_hex(&theme.palette.warning).is_some());
        assert!(Theme::parse_hex(&theme.palette.success).is_some());
    }

    #[test]
    fn base_style_uses_bg_and_fg() {
        let theme = Theme::default();
        let style = theme.base_style();
        assert!(style.bg.is_some());
        assert!(style.fg.is_some());
    }

    #[test]
    fn error_style_is_bold() {
        let theme = Theme::default();
        let style = theme.error_style();
        assert!(style.add_modifier.contains(Modifier::BOLD));
    }

    #[test]
    fn theme_deserialize_from_toml() {
        let toml_str = r##"
[palette]
bg = "#000000"
fg = "#ffffff"
accent_primary = "#ff00ff"
"##;
        let theme: Theme = toml::from_str(toml_str).unwrap();
        assert_eq!(theme.palette.bg, "#000000");
        assert_eq!(theme.palette.fg, "#ffffff");
        assert_eq!(theme.palette.accent_primary, "#ff00ff");
        // Unset fields should have defaults.
        assert_eq!(theme.palette.error, default_error());
    }
}
