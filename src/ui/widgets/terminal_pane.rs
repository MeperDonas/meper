use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Text;
use ratatui::widgets::{Block, Borders, Paragraph, Widget};

/// Renders ANSI-parsed terminal output from a [`PaneState`] as a scrollable
/// paragraph with an optional focus indicator border.
///
/// Uses the pre-parsed `terminal_screen` field (populated by the vt100 parser
/// in the event loop) instead of raw PTY bytes.
pub struct TerminalPane<'a> {
    /// The pane state to render (borrowed, not owned).
    pub pane: &'a crate::core::pane_state::PaneState,
    /// Whether this pane currently has focus.
    pub focused: bool,
}

impl<'a> Widget for TerminalPane<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        // Use the ANSI-parsed screen text for clean rendering.
        let text = if self.pane.terminal_screen.is_empty() {
            // Fallback: raw scrollback if parser hasn't produced output yet.
            String::from_utf8_lossy(&self.pane.scrollback).to_string()
        } else {
            self.pane.terminal_screen.clone()
        };

        // Build lines from the text, keeping only the last N lines
        // that fit the terminal height (minus border).
        let inner_height = area.height.saturating_sub(2) as usize;
        let all_lines: Vec<&str> = text.lines().collect();
        let start = all_lines.len().saturating_sub(inner_height.max(1));

        let display_lines: Vec<&str> = all_lines.into_iter().skip(start).collect();
        let display_text = Text::from(display_lines.join("\n"));

        // Border color: accent when focused, dim when not.
        let border_style = if self.focused {
            Style::default().fg(Color::Cyan)
        } else {
            Style::default().fg(Color::DarkGray)
        };

        let title = if self.pane.title.is_empty() {
            format!("pane {}", self.pane.id.0)
        } else {
            self.pane.title.clone()
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style)
            .title(title);

        Paragraph::new(display_text).block(block).render(area, buf);
    }
}
