use crate::core::workspace::Workspace;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Span;
use ratatui::widgets::Widget;

/// Enhanced TabBar widget — renders tab names with visual polish.
///
/// - Active tab: accent color background + bold text.
/// - Inactive tabs: dim text.
/// - Separator between tabs: "│".
/// - "+" button at the end (visual only).
pub struct TabBar<'a> {
    /// All workspace tabs to display.
    pub workspaces: &'a [Workspace],
    /// Index of the currently active workspace.
    pub active_index: usize,
}

impl Widget for TabBar<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width == 0 || area.height == 0 {
            return;
        }

        let active_bg = Color::Rgb(60, 60, 80);
        let inactive_bg = Color::Rgb(26, 27, 38);
        let active_fg = Color::Rgb(26, 27, 38);
        let inactive_fg = Color::Gray;
        let separator_fg = Color::Rgb(59, 66, 97);
        let bar_bg = Color::Rgb(22, 22, 30);

        let mut x = area.x;

        for (i, ws) in self.workspaces.iter().enumerate() {
            // Separator before each tab (except first).
            if i > 0 {
                for dy in 0..area.height {
                    buf.set_span(
                        x,
                        area.y + dy,
                        &Span::styled("\u{2502}", Style::default().fg(separator_fg).bg(bar_bg)),
                        1,
                    );
                }
                x += 1;
            }

            let is_active = i == self.active_index;
            let fg = if is_active { active_fg } else { inactive_fg };
            let bg = if is_active { active_bg } else { inactive_bg };

            let label = ws.name.clone();
            let tab_width = label.len().saturating_add(2);

            // Stop if we run out of horizontal space.
            if x + tab_width as u16 > area.x + area.width {
                break;
            }

            // Left padding.
            for dy in 0..area.height {
                buf.set_span(x, area.y + dy, &Span::styled(" ", Style::default().bg(bg)), 1);
            }
            x += 1;

            // Tab label.
            let label_style = Style::default().fg(fg).bg(bg);
            let mut char_x = x;
            for ch in label.chars() {
                if char_x >= area.x + area.width {
                    break;
                }
                for dy in 0..area.height {
                    buf.set_string(char_x, area.y + dy, ch.to_string(), label_style);
                }
                char_x += 1;
            }
            x = char_x;

            // Right padding.
            for dy in 0..area.height {
                buf.set_span(x, area.y + dy, &Span::styled(" ", Style::default().bg(bg)), 1);
            }
            x += 1;
        }

        // "+" new tab button at the end (visual only).
        let plus_width = 3u16;
        if x + plus_width <= area.x + area.width {
            let plus_style =
                Style::default().fg(Color::Gray).bg(Color::Rgb(30, 30, 40));
            for dy in 0..area.height {
                buf.set_span(
                    x,
                    area.y + dy,
                    &Span::styled(" ", Style::default().bg(Color::Rgb(30, 30, 40))),
                    1,
                );
            }
            x += 1;
            for dy in 0..area.height {
                buf.set_string(x, area.y + dy, "+", plus_style);
            }
            x += 1;
            for dy in 0..area.height {
                buf.set_span(
                    x,
                    area.y + dy,
                    &Span::styled(" ", Style::default().bg(Color::Rgb(30, 30, 40))),
                    1,
                );
            }
            x += 1;
        }

        // Fill remaining space with bar background.
        while x < area.x + area.width {
            for dy in 0..area.height {
                buf.set_span(
                    x,
                    area.y + dy,
                    &Span::styled(" ", Style::default().bg(bar_bg)),
                    1,
                );
            }
            x += 1;
        }
    }
}
