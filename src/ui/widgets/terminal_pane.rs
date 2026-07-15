use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Text;
use ratatui::widgets::{Block, BorderType, Borders, Paragraph, Widget};

/// Renders ANSI-parsed terminal output with a scrollable viewport.
///
/// Uses `scroll_offset` for mouse-wheel scrolling and visual polish:
/// - Focused pane: bold title, accent color border, rounded borders.
/// - Unfocused pane: dim border.
pub struct TerminalPane<'a> {
    /// The pane state to render (borrowed, not owned).
    pub pane: &'a crate::core::pane_state::PaneState,
    /// Whether this pane currently has focus.
    pub focused: bool,
}

impl<'a> Widget for TerminalPane<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let text = if self.pane.terminal_screen.is_empty() {
            String::from_utf8_lossy(&self.pane.scrollback).to_string()
        } else {
            self.pane.terminal_screen.clone()
        };

        let inner_height = area.height.saturating_sub(2) as usize;
        let all_lines: Vec<&str> = text.lines().collect();

        // Apply scroll offset: skip the first N lines.
        let offset = self.pane.scroll_offset.min(all_lines.len().saturating_sub(1));
        let visible = &all_lines[offset..];
        let start = visible.len().saturating_sub(inner_height.max(1));

        let display_lines: Vec<&str> = visible.iter().skip(start).copied().collect();
        let display_text = Text::from(display_lines.join("\n"));

        let border_style = if self.focused {
            Style::default().fg(Color::Rgb(122, 162, 247))
        } else {
            Style::default().fg(Color::Rgb(59, 66, 97))
        };

        let title = if self.pane.title.is_empty() {
            format!("pane {}", self.pane.id.0)
        } else {
            self.pane.title.clone()
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style)
            .border_type(BorderType::Rounded)
            .title(title);

        // Use bold for focused pane title if supported.
        Paragraph::new(display_text)
            .block(block)
            .style(Style::default().fg(Color::Rgb(192, 202, 245)))
            .render(area, buf);
    }
}
