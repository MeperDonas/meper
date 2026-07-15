//! Vertical workspace sidebar — Herdr-style workspace switcher.
//!
//! Renders workspace icons/names in a narrow vertical column on the left
//! side of the screen. Active workspace gets accent highlight.

use crate::core::workspace::Workspace;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Span;
use ratatui::widgets::Widget;

/// Vertical sidebar showing workspace tabs with icons.
///
/// Each workspace gets one row: an icon character + optional label.
/// Active workspace has accent background. A "+" button at the bottom
/// allows creating new workspaces.
pub struct TabBar<'a> {
    pub workspaces: &'a [Workspace],
    pub active_index: usize,
}

impl Widget for TabBar<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width < 3 || area.height == 0 {
            return;
        }

        let bg = Color::Rgb(22, 22, 30); // #16161e
        let active_bg = Color::Rgb(122, 162, 247); // #7aa2f7
        let inactive_fg = Color::Rgb(100, 100, 120);
        let active_fg = Color::Rgb(22, 22, 30);
        let separator = Color::Rgb(40, 40, 55);

        // Fill entire column background.
        for row in 0..area.height {
            buf.set_span(area.x, area.y + row, &Span::styled("  ", Style::default().bg(bg)), 2);
            if area.width > 2 {
                buf.set_span(
                    area.x + 2,
                    area.y + row,
                    &Span::styled(" ", Style::default().bg(bg)),
                    (area.width.saturating_sub(2)) as u16,
                );
            }
        }

        let mut y = area.y;

        for (i, ws) in self.workspaces.iter().enumerate() {
            if y >= area.y + area.height {
                break;
            }
            let is_active = i == self.active_index;
            let row_bg = if is_active { active_bg } else { bg };
            let row_fg = if is_active { active_fg } else { inactive_fg };
            let style = Style::default().fg(row_fg).bg(row_bg);

            // Render icon (first char of name) + vertical bar indicator for active.
            let icon = ws.name.chars().next().unwrap_or('?').to_uppercase().next().unwrap_or('?');
            let indicator = if is_active { "▐" } else { " " };

            let line = format!("{}{}", indicator, icon);
            buf.set_string(area.x, y, &line, style);
            buf.set_span(area.x + 2, y, &Span::styled(" ", Style::default().bg(row_bg)), 1);

            // Full workspace name in a wider column (if space allows).
            if area.width >= 10 {
                let name = if ws.name.len() > area.width.saturating_sub(4) as usize {
                    &ws.name[..area.width.saturating_sub(4) as usize]
                } else {
                    &ws.name
                };
                buf.set_string(area.x + 3, y, name, style);
            }

            y += 1;
        }

        // Separator line.
        if y < area.y + area.height {
            for x in 0..area.width {
                buf.set_span(
                    area.x + x,
                    y,
                    &Span::styled("\u{2500}", Style::default().fg(separator).bg(bg)),
                    1,
                );
            }
            y += 1;
        }

        // "+" new tab button.
        if y < area.y + area.height {
            let plus_style = Style::default().fg(Color::Gray).bg(bg);
            buf.set_string(area.x + 1, y, "+", plus_style);
            buf.set_string(area.x + 2, y, "New", plus_style);
        }
    }
}
