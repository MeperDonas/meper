use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::Widget;

/// Renders the bottom status bar showing meper branding and prefix state.
pub struct StatusBar {
    pub prefix_active: bool,
}

impl Widget for StatusBar {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let text = if self.prefix_active {
            " meper | PREFIX "
        } else {
            " meper | Ctrl+a "
        };

        let style = if self.prefix_active {
            Style::default().fg(Color::Black).bg(Color::Yellow)
        } else {
            Style::default().fg(Color::White).bg(Color::DarkGray)
        };

        Line::styled(text, style).render(area, buf);
    }
}
