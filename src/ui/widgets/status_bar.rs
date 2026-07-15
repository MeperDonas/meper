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

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    #[test]
    fn renders_branding_in_normal_mode() {
        let area = Rect::new(0, 0, 20, 1);
        let mut buf = Buffer::empty(area);

        StatusBar {
            prefix_active: false,
        }
        .render(area, &mut buf);

        // Collect rendered text from the buffer.
        let rendered: String = (0..area.width)
            .map(|x| buf.cell((x, 0)).map(|c| c.symbol()).unwrap_or(" "))
            .collect::<Vec<_>>()
            .join("");

        assert!(
            rendered.contains("meper"),
            "status bar should contain 'meper', got: '{rendered}'"
        );
        assert!(
            rendered.contains("Ctrl+a"),
            "status bar should show Ctrl+a hint, got: '{rendered}'"
        );
    }

    #[test]
    fn renders_prefix_mode() {
        let area = Rect::new(0, 0, 20, 1);
        let mut buf = Buffer::empty(area);

        StatusBar {
            prefix_active: true,
        }
        .render(area, &mut buf);

        let rendered: String = (0..area.width)
            .map(|x| buf.cell((x, 0)).map(|c| c.symbol()).unwrap_or(" "))
            .collect::<Vec<_>>()
            .join("");

        assert!(
            rendered.contains("PREFIX"),
            "status bar should show PREFIX indicator, got: '{rendered}'"
        );
    }
}
