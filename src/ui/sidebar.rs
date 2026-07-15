use crate::core::pane_state::{Agent, AgentState, PaneState};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Widget};

/// Renders the sidebar overlay showing agent status per pane.
///
/// Occupies the left 20% of the terminal when toggled.
pub struct Sidebar<'a> {
    /// All pane states to display.
    pub panes: &'a [PaneState],
    /// The currently active pane ID.
    pub active_pane: Option<crate::core::pane_state::PaneId>,
}

impl<'a> Widget for Sidebar<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        // Sidebar background
        let block = Block::default()
            .borders(Borders::RIGHT)
            .border_style(Style::default().fg(Color::DarkGray))
            .style(Style::default().bg(Color::Rgb(30, 30, 30)))
            .title(" Panes ");
        let inner = block.inner(area);
        block.render(area, buf);

        // If no content area (tiny terminal), bail.
        if inner.width == 0 || inner.height == 0 {
            return;
        }

        let max_items = inner.height as usize;

        for (i, pane) in self.panes.iter().enumerate().take(max_items) {
            let y = inner.y + i as u16;

            // Highlight active pane
            let is_active = self.active_pane == Some(pane.id);
            let bg = if is_active { Color::Rgb(50, 50, 60) } else { Color::Rgb(30, 30, 30) };

            // Agent icon
            let icon = agent_icon(pane.agent, pane.agent_state);
            let icon_span = Span::styled(icon, Style::default().fg(agent_color(pane.agent_state)));

            // Pane name (truncated to fit)
            let name = if pane.title.is_empty() {
                format!("pane {}", pane.id.0)
            } else {
                pane.title.clone()
            };

            let max_name_width = inner.width.saturating_sub(6) as usize;
            let name_display = if name.len() > max_name_width {
                format!("{}…", &name[..max_name_width.saturating_sub(1)])
            } else {
                name
            };

            // Active indicator
            let pointer = if is_active { "▶ " } else { "  " };

            let mut spans = vec![
                Span::styled(
                    pointer,
                    Style::default().fg(if is_active { Color::Cyan } else { Color::DarkGray }),
                ),
                Span::styled(icon_span.content.to_string(), icon_span.style),
                Span::styled(" ", Style::default()),
                Span::styled(
                    name_display,
                    Style::default().fg(if is_active { Color::White } else { Color::Gray }),
                ),
            ];

            // Fill the rest of the line with background
            let line_len: usize = spans.iter().map(|s| s.content.len()).sum();
            if line_len < inner.width as usize {
                spans.push(Span::styled(
                    " ".repeat(inner.width as usize - line_len),
                    Style::default().bg(bg),
                ));
            }

            let line = Line::from(spans).style(Style::default().bg(bg));
            line.render(Rect { x: inner.x, y, width: inner.width, height: 1 }, buf);
        }
    }
}

// ---- agent icon mapping ---------------------------------------------------

fn agent_icon(agent: Option<Agent>, state: AgentState) -> &'static str {
    match (agent, state) {
        (Some(Agent::Shell), AgentState::Idle) => "$",
        (Some(Agent::Shell), AgentState::Working) => "$",
        (Some(Agent::Shell), _) => "$",
        (Some(Agent::TestRunner), AgentState::Working) => "T",
        (Some(Agent::TestRunner), AgentState::Error) => "T",
        (Some(Agent::TestRunner), _) => "T",
        (Some(Agent::Git), AgentState::Working) => "G",
        (Some(Agent::Git), _) => "G",
        (Some(Agent::BuildTool), AgentState::Working) => "B",
        (Some(Agent::BuildTool), AgentState::Error) => "B",
        (Some(Agent::BuildTool), _) => "B",
        (Some(Agent::Node), AgentState::Working) => "N",
        (Some(Agent::Node), AgentState::Error) => "N",
        (Some(Agent::Node), _) => "N",
        (Some(Agent::Python), AgentState::Working) => "P",
        (Some(Agent::Python), AgentState::Error) => "P",
        (Some(Agent::Python), _) => "P",
        (Some(Agent::Rust), AgentState::Working) => "R",
        (Some(Agent::Rust), AgentState::Error) => "R",
        (Some(Agent::Rust), _) => "R",
        (Some(Agent::Docker), AgentState::Working) => "D",
        (Some(Agent::Docker), _) => "D",
        (Some(Agent::Ssh), AgentState::Working) => "S",
        (Some(Agent::Ssh), _) => "S",
        (None, _) | (Some(Agent::Unknown), _) => "?",
    }
}

fn agent_color(state: AgentState) -> Color {
    match state {
        AgentState::Idle => Color::Gray,
        AgentState::Working => Color::Cyan,
        AgentState::Blocked => Color::Yellow,
        AgentState::Error => Color::Red,
        AgentState::Unknown => Color::DarkGray,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::pane_state::{PaneId, PaneState};

    #[test]
    fn sidebar_renders_pane_names() {
        let panes = vec![PaneState::new(PaneId(0), "powershell"), PaneState::new(PaneId(1), "cmd")];
        let sidebar = Sidebar { panes: &panes, active_pane: Some(PaneId(0)) };

        let area = Rect::new(0, 0, 20, 10);
        let mut buf = Buffer::empty(area);
        sidebar.render(area, &mut buf);

        // Collect rendered content.
        let mut rendered = String::new();
        for y in 0..area.height {
            for x in 0..area.width {
                if let Some(cell) = buf.cell((x, y)) {
                    rendered.push_str(cell.symbol());
                } else {
                    rendered.push(' ');
                }
            }
        }

        assert!(
            rendered.contains("powershell"),
            "sidebar should show pane name, got first 100 chars: {}",
            &rendered[..rendered.len().min(100)]
        );
    }

    #[test]
    fn agent_icons_map_correctly() {
        assert_eq!(agent_icon(Some(Agent::Shell), AgentState::Idle), "$");
        assert_eq!(agent_icon(Some(Agent::TestRunner), AgentState::Working), "T");
        assert_eq!(agent_icon(Some(Agent::Git), AgentState::Working), "G");
        assert_eq!(agent_icon(Some(Agent::BuildTool), AgentState::Working), "B");
        assert_eq!(agent_icon(None, AgentState::Unknown), "?");
    }

    #[test]
    fn agent_colors_map_correctly() {
        assert_eq!(agent_color(AgentState::Idle), Color::Gray);
        assert_eq!(agent_color(AgentState::Working), Color::Cyan);
        assert_eq!(agent_color(AgentState::Error), Color::Red);
        assert_eq!(agent_color(AgentState::Blocked), Color::Yellow);
        assert_eq!(agent_color(AgentState::Unknown), Color::DarkGray);
    }
}
