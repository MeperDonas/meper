use crate::core::pane_state::AgentState;
use crate::core::state::AppState;
use crate::ui::command_palette::{ActionRegistry, FuzzyMatcher};
use crate::ui::sidebar::Sidebar;
use crate::ui::widgets::status_bar::StatusBar;
use crate::ui::widgets::tab_bar::TabBar;
use crate::ui::widgets::terminal_pane::TerminalPane;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, StatefulWidget, Widget};
use std::sync::Arc;
use tokio::sync::RwLock;
use tokio::sync::watch;

/// Top-level ratatui widget that lays out panes, status bar, and overlays.
pub struct AppWidget;

impl StatefulWidget for AppWidget {
    type State = AppState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        // Layer 0: background
        buf.set_style(area, Style::default().bg(Color::Black));

        // Layout: left sidebar (3 cols) + right: pane area + status bar (1 row bottom)
        let sidebar_width = 3u16;
        let hsplit = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(sidebar_width), Constraint::Min(0)])
            .split(area);

        let sidebar_area = hsplit[0];
        let right_area = hsplit[1];

        // Right area split: pane area + status bar at bottom
        let vsplit = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(0), Constraint::Length(1)])
            .split(right_area);

        let pane_area = vsplit[0];

        // Render workspace sidebar (always visible).
        TabBar {
            workspaces: &state.workspaces,
            active_index: state.active_workspace,
        }
        .render(sidebar_area, buf);

        // Disconnected overlay: full-screen message when server connection is lost.
        if state.disconnected {
            let center_w = 40u16.min(area.width);
            let center_h = 5u16.min(area.height);
            let x = (area.width.saturating_sub(center_w)) / 2;
            let y = (area.height.saturating_sub(center_h)) / 2;
            let popup = Rect { x: area.x + x, y: area.y + y, width: center_w, height: center_h };
            Clear.render(popup, buf);
            let block = Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::Red))
                .title(" Disconnected ")
                .style(Style::default().bg(Color::Rgb(40, 40, 40)));
            block.render(popup, buf);

            let text_area = Rect {
                x: popup.x + 2,
                y: popup.y + 2,
                width: popup.width.saturating_sub(4),
                height: 1,
            };
            Paragraph::new(ratatui::text::Text::styled(
                "Connection lost. Reconnecting...",
                Style::default().fg(Color::White),
            ))
            .render(text_area, buf);

            StatusBar {
                prefix_active: state.prefix.is_some(),
                pane_count: state.pane_count(),
                active_agent: None,
                active_agent_state: AgentState::Unknown,
                session_name: "meper",
            }
            .render(vsplit[1], buf);
            return;
        }

        // Render panes. If no panes exist, show a placeholder.
        if state.panes().is_empty() {
            StatusBar {
                prefix_active: state.prefix.is_some(),
                pane_count: 0,
                active_agent: None,
                active_agent_state: AgentState::Unknown,
                session_name: "meper",
            }
            .render(vsplit[1], buf);
            return;
        }

        // Layer 1: compute pane layout using the binary tree.
        let pane_rects = state.pane_tree().compute_layout(pane_area);
        let active_id = state.active_pane();

        for (pane_id, rect) in &pane_rects {
            if let Some(pane) = state.panes().iter().find(|p| p.id == *pane_id) {
                let focused = active_id == Some(*pane_id);
                TerminalPane { pane, focused }.render(*rect, buf);
            }
        }

        // Layer 2: status bar at the bottom
        let pane_count = state.pane_count();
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
        .render(vsplit[1], buf);

        // Layer 3: sidebar overlay (left 20%)
        if state.sidebar_visible {
            let sidebar_width = (area.width as f64 * 0.2).max(15.0) as u16;
            let sidebar_area = Rect {
                x: area.x,
                y: area.y,
                width: sidebar_width,
                height: area.height.saturating_sub(1),
            };
            Clear.render(sidebar_area, buf);
            Sidebar { panes: state.panes(), active_pane: active_id }.render(sidebar_area, buf);
        }

        // Layer 4: command palette modal overlay (centered)
        if state.palette_open {
            let popup_w = (area.width / 2).min(60);
            let popup_h = (area.height / 2).min(16);
            let popup_x = (area.width.saturating_sub(popup_w)) / 2;
            let popup_y = (area.height.saturating_sub(popup_h)) / 2;
            let popup_area =
                Rect { x: area.x + popup_x, y: area.y + popup_y, width: popup_w, height: popup_h };

            Clear.render(popup_area, buf);
            let block = Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::Cyan))
                .title(" Command Palette ")
                .style(Style::default().bg(Color::Rgb(40, 40, 40)));
            block.render(popup_area, buf);

            // Search bar with magnifying glass icon.
            let search_area = Rect {
                x: popup_area.x + 1,
                y: popup_area.y + 1,
                width: popup_area.width.saturating_sub(2),
                height: 1,
            };
            let search_text = if state.palette_query.is_empty() {
                "\u{1F50D} Type to search...".to_string()
            } else {
                format!("\u{1F50D} {}", state.palette_query)
            };
            Paragraph::new(ratatui::text::Text::styled(
                search_text,
                Style::default().fg(if state.palette_query.is_empty() {
                    Color::Gray
                } else {
                    Color::White
                }),
            ))
            .render(search_area, buf);

            // Fuzzy-matched results.
            let registry = ActionRegistry::with_defaults();
            let max_results = popup_h.saturating_sub(3) as usize;
            let results = FuzzyMatcher::filter(&state.palette_query, registry.all(), max_results);

            if results.is_empty() && !state.palette_query.is_empty() {
                let no_match_area = Rect {
                    x: popup_area.x + 1,
                    y: popup_area.y + 2,
                    width: popup_area.width.saturating_sub(2),
                    height: 1,
                };
                Paragraph::new(ratatui::text::Text::styled(
                    "No matches",
                    Style::default().fg(Color::DarkGray),
                ))
                .render(no_match_area, buf);
            } else {
                for (i, result) in results.iter().enumerate() {
                    let y = popup_area.y + 2 + i as u16;
                    if y >= popup_area.y + popup_area.height - 1 {
                        break;
                    }
                    let row_area = Rect {
                        x: popup_area.x + 1,
                        y,
                        width: popup_area.width.saturating_sub(2),
                        height: 1,
                    };
                    let is_selected = i == state.palette_selected;
                    let fg = if is_selected { Color::Cyan } else { Color::White };
                    let bg =
                        if is_selected { Color::Rgb(60, 60, 70) } else { Color::Rgb(40, 40, 40) };
                    let cat_label = result.action.category.label();
                    let text = format!(
                        " {}  {}  {}",
                        if is_selected { "▶" } else { " " },
                        cat_label,
                        result.action.label
                    );
                    let line = ratatui::text::Line::styled(text, Style::default().fg(fg).bg(bg));
                    line.render(row_area, buf);
                }
            }

            // Keyboard hints at the bottom of the palette.
            let hint_y = popup_area.y + popup_area.height.saturating_sub(1);
            if hint_y > popup_area.y {
                let hint_area = Rect {
                    x: popup_area.x + 1,
                    y: hint_y,
                    width: popup_area.width.saturating_sub(2),
                    height: 1,
                };
                let hints = "Enter: execute  Esc: close  \u{2191}\u{2193}: navigate";
                Paragraph::new(ratatui::text::Text::styled(
                    hints,
                    Style::default().fg(Color::DarkGray),
                ))
                .render(hint_area, buf);
            }
        }
    }
}

/// Blocking render loop: waits for state-change notifications, then draws.
pub async fn render_loop(
    state: Arc<RwLock<AppState>>,
    mut terminal: ratatui::Terminal<ratatui::backend::CrosstermBackend<std::io::Stdout>>,
    mut render_rx: watch::Receiver<bool>,
) -> anyhow::Result<()> {
    loop {
        if render_rx.changed().await.is_err() {
            break;
        }
        while render_rx.has_changed().unwrap_or(false) {
            render_rx.borrow_and_update();
        }

        let mut s = state.write().await;
        terminal.draw(|f| {
            f.render_stateful_widget(AppWidget, f.area(), &mut *s);
        })?;
    }

    Ok(())
}
