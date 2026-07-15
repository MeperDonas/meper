use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Text;
use ratatui::widgets::{Block, Borders, Paragraph, Widget};

/// Renders buffered PTY output from a [`PaneState`] as a scrollable paragraph
/// with an optional focus indicator border.
pub struct TerminalPane<'a> {
    /// The pane state to render (borrowed, not owned).
    pub pane: &'a crate::core::pane_state::PaneState,
    /// Whether this pane currently has focus.
    pub focused: bool,
}

impl<'a> Widget for TerminalPane<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        // Convert raw bytes to a lossy UTF-8 string for display.
        let text = String::from_utf8_lossy(&self.pane.scrollback);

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
