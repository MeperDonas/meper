use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Text;
use ratatui::widgets::{Paragraph, Widget};

/// Renders buffered PTY output as a scrollable paragraph.
pub struct TerminalPane {
    pub buffer: Vec<u8>,
}

impl Widget for TerminalPane {
    fn render(self, area: Rect, buf: &mut Buffer) {
        // Convert raw bytes to a lossy UTF-8 string for display.
        let text = String::from_utf8_lossy(&self.buffer);

        // Build lines from the text, keeping only the last N lines
        // that fit the terminal height.
        let all_lines: Vec<&str> = text.lines().collect();
        let visible = area.height as usize;
        let start = all_lines.len().saturating_sub(visible);

        let display_lines: Vec<&str> = all_lines.into_iter().skip(start).collect();
        let display_text = Text::from(display_lines.join("\n"));

        Paragraph::new(display_text).render(area, buf);
    }
}
