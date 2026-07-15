use crate::core::pane_state::AgentState;
use crate::core::state::AppState;
use crate::ui::widgets::status_bar::StatusBar;
use crate::ui::widgets::terminal_pane::TerminalPane;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, StatefulWidget, Widget};
use std::sync::{Arc, Mutex};
use tokio::sync::watch;

/// Top-level ratatui widget that lays out panes, status bar, and overlays.
pub struct AppWidget;

impl StatefulWidget for AppWidget {
    type State = AppState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        // Layer 0: background
        buf.set_style(area, Style::default().bg(Color::Black));

        // Layout: status bar (1 row) + pane area (rest)
        let main = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Min(0)])
            .split(area);

        let pane_area = main[1];

        // Render panes. If no panes exist, show a placeholder.
        if state.pane_tree.is_empty() {
            // Layer 1: pane area — empty state
            StatusBar {
                prefix_active: state.prefix.is_some(),
                pane_count: 0,
                active_agent: None,
                active_agent_state: AgentState::Unknown,
                session_name: "meper",
            }
            .render(main[0], buf);
            return;
        }

        // Layer 1: split pane area into horizontal or vertical sections.
        // For now, simple vertical stack. PaneTree.compute_layout()
        // (Phase 2B) will provide proper binary tree geometry.
        let pane_count = state.pane_tree.len();
        let constraints: Vec<Constraint> = (0..pane_count)
            .map(|_| Constraint::Ratio(1, pane_count as u32))
            .collect();

        let pane_rects = Layout::default()
            .direction(Direction::Horizontal)
            .constraints(constraints)
            .split(pane_area);

        for (i, pane) in state.pane_tree.iter().enumerate() {
            if i < pane_rects.len() {
                let focused = state.active_pane == Some(pane.id);
                TerminalPane { pane, focused }.render(pane_rects[i], buf);
            }
        }

        // Layer 2: status bar (always on top of pane area — actually it goes
        // at the bottom of the full area).
        let active_pane_data = state.active_pane_state();
        StatusBar {
            prefix_active: state.prefix.is_some(),
            pane_count,
            active_agent: active_pane_data.and_then(|p| p.agent),
            active_agent_state: active_pane_data
                .map(|p| p.agent_state)
                .unwrap_or(AgentState::Unknown),
            session_name: "meper",
        }
        .render(main[0], buf);

        // Layer 3: sidebar overlay (left 20%)
        if state.sidebar_visible {
            let sidebar_width = (area.width as f64 * 0.2).max(15.0) as u16;
            let sidebar_area = Rect {
                x: area.x,
                y: area.y + 1,
                width: sidebar_width,
                height: area.height.saturating_sub(1),
            };
            // Clear the area behind the sidebar to prevent double-drawing.
            Clear.render(sidebar_area, buf);
            let sidebar_block = Block::default()
                .borders(Borders::RIGHT)
                .border_style(Style::default().fg(Color::DarkGray))
                .style(Style::default().bg(Color::Rgb(30, 30, 30)));
            sidebar_block.render(sidebar_area, buf);

            // Render pane list inside sidebar.
            let inner = {
                let mut r = sidebar_area;
                r.x += 1;
                r.width = r.width.saturating_sub(2);
                r.y += 1;
                r.height = r.height.saturating_sub(2);
                r
            };
            for (i, pane) in state.pane_tree.iter().enumerate() {
                if i as u16 >= inner.height {
                    break;
                }
                let line_rect = Rect {
                    x: inner.x,
                    y: inner.y + i as u16,
                    width: inner.width,
                    height: 1,
                };
                let name = if pane.title.is_empty() {
                    format!("pane {}", pane.id.0)
                } else {
                    pane.title.clone()
                };
                let is_active = state.active_pane == Some(pane.id);
                let style = if is_active {
                    Style::default().fg(Color::Cyan)
                } else {
                    Style::default().fg(Color::Gray)
                };
                let text = format!(" {} {}", if is_active { "▶" } else { " " }, name);
                Paragraph::new(ratatui::text::Text::styled(text, style))
                    .render(line_rect, buf);
            }
        }

        // Layer 4: command palette modal overlay (centered)
        if state.palette_open {
            let popup_w = (area.width / 2).min(60);
            let popup_h = (area.height / 3).min(12);
            let popup_x = (area.width.saturating_sub(popup_w)) / 2;
            let popup_y = (area.height.saturating_sub(popup_h)) / 2;
            let popup_area = Rect {
                x: area.x + popup_x,
                y: area.y + popup_y,
                width: popup_w,
                height: popup_h,
            };

            Clear.render(popup_area, buf);
            let block = Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::Cyan))
                .title(" Command Palette ")
                .style(Style::default().bg(Color::Rgb(40, 40, 40)));
            block.render(popup_area, buf);

            // Search bar placeholder (Phase 2D will wire real input).
            let search_area = Rect {
                x: popup_area.x + 1,
                y: popup_area.y + 1,
                width: popup_area.width.saturating_sub(2),
                height: 1,
            };
            Paragraph::new(ratatui::text::Text::styled(
                "Type to search... (Esc to close)",
                Style::default().fg(Color::Gray),
            ))
            .render(search_area, buf);
        }
    }
}

/// Blocking render loop: waits for state-change notifications, then draws.
///
/// Takes ownership of the terminal and returns it on exit so the caller
/// can perform cleanup (disable raw mode, leave alternate screen).
pub async fn render_loop(
    state: Arc<Mutex<AppState>>,
    mut terminal: ratatui::Terminal<ratatui::backend::CrosstermBackend<std::io::Stdout>>,
    mut render_rx: watch::Receiver<bool>,
) -> anyhow::Result<()> {
    loop {
        if render_rx.changed().await.is_err() {
            // Sender dropped → event loop exited.
            break;
        }

        // Drain any accumulated notifications so we only redraw once
        // even if multiple mutations happened between frames.
        while render_rx.has_changed().unwrap_or(false) {
            render_rx.borrow_and_update();
        }

        terminal.draw(|f| {
            let mut s = state.lock().expect("poisoned mutex");
            f.render_stateful_widget(AppWidget, f.area(), &mut *s);
        })?;
    }

    Ok(())
}
