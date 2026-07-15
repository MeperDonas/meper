use crate::core::workspace::Workspace;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Span;
use ratatui::widgets::Widget;

/// Minimal TabBar widget — renders tab names in a single row.
///
/// The active tab gets an accent background; inactive tabs use
/// a muted style. No mouse interaction in this phase.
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
        let inactive_bg = Color::Rgb(30, 30, 40);
        let active_fg = Color::White;
        let inactive_fg = Color::Gray;

        let mut x = area.x;

        for (i, ws) in self.workspaces.iter().enumerate() {
            let is_active = i == self.active_index;
            let fg = if is_active { active_fg } else { inactive_fg };
            let bg = if is_active { active_bg } else { inactive_bg };

            let label = ws.name.clone();
            let tab_width = label.len().saturating_add(2); // padding on each side

            // Stop if we run out of horizontal space.
            if x + tab_width as u16 > area.x + area.width {
                break;
            }

            // Left padding space.
            if x < area.x + area.width {
                for dy in 0..area.height {
                    buf.set_span(x, area.y + dy, &Span::styled(" ", Style::default().bg(bg)), 1);
                }
            }
            x += 1;

            // Tab label.
            if x < area.x + area.width {
                let mut char_x = x;
                for ch in label.chars() {
                    if char_x >= area.x + area.width {
                        break;
                    }
                    for dy in 0..area.height {
                        buf.set_string(
                            char_x,
                            area.y + dy,
                            &ch.to_string(),
                            Style::default().fg(fg).bg(bg),
                        );
                    }
                    char_x += 1;
                }
                x = char_x;
            }

            // Right padding.
            if x < area.x + area.width {
                for dy in 0..area.height {
                    buf.set_span(x, area.y + dy, &Span::styled(" ", Style::default().bg(bg)), 1);
                }
            }
            x += 1;
        }

        // Fill the rest of the tab bar area with default background.
        while x < area.x + area.width {
            for dy in 0..area.height {
                buf.set_span(
                    x,
                    area.y + dy,
                    &Span::styled(" ", Style::default().bg(Color::Rgb(20, 20, 30))),
                    1,
                );
            }
            x += 1;
        }
    }
}
