use crate::core::pane_state::{Agent, AgentState, PaneState};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Widget};

/// Renders the sidebar overlay showing agent status per pane.
///
/// Traffic-light design: each pane gets a colored dot (Green=Idle,
/// Yellow=Working, Red=Error, Gray=Unknown) followed by the agent
/// icon and pane title. The active pane has a ">" indicator.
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
        let sidebar_bg = Color::Rgb(22, 22, 30);
        let border_fg = Color::Rgb(59, 66, 97);

        let block = Block::default()
            .borders(Borders::RIGHT)
            .border_style(Style::default().fg(border_fg))
            .style(Style::default().bg(sidebar_bg))
            .title(" Panes ");
        let inner = block.inner(area);
        block.render(area, buf);

        if inner.width == 0 || inner.height == 0 {
            return;
        }

        let max_items = inner.height as usize;

        for (i, pane) in self.panes.iter().enumerate().take(max_items) {
            let y = inner.y + i as u16;

            let is_active = self.active_pane == Some(pane.id);
            let row_bg = if is_active { Color::Rgb(50, 50, 60) } else { sidebar_bg };

            // Active indicator arrow.
            let pointer = if is_active { ">" } else { " " };

            // Traffic-light dot color.
            let dot_color = state_dot_color(pane.agent_state);
            let dot = "\u{25CF} "; // ●

            // Agent icon.
            let icon = agent_icon(pane.agent, pane.agent_state);

            // Pane name (truncated).
            let name = if pane.title.is_empty() {
                format!("pane {}", pane.id.0)
            } else {
                pane.title.clone()
            };

            let prefix_len = 5usize; // "> ● X "
            let max_name_width = inner.width.saturating_sub(prefix_len as u16) as usize;
            let name_display = if name.len() > max_name_width {
                format!("{}...", &name[..max_name_width.saturating_sub(3)])
            } else {
                name
            };

            let spans = vec![
                Span::styled(
                    pointer,
                    Style::default().fg(if is_active { Color::Cyan } else { Color::DarkGray }),
                ),
                Span::styled(" ", Style::default().bg(row_bg)),
                Span::styled(dot, Style::default().fg(dot_color).bg(row_bg)),
                Span::styled(
                    icon,
                    Style::default()
                        .fg(agent_color(pane.agent_state))
                        .bg(row_bg),
                ),
                Span::styled(" ", Style::default().bg(row_bg)),
                Span::styled(
                    name_display,
                    Style::default()
                        .fg(if is_active { Color::White } else { Color::Gray })
                        .bg(row_bg),
                ),
            ];

            let line = Line::from(spans).style(Style::default().bg(row_bg));
            line.render(Rect { x: inner.x, y, width: inner.width, height: 1 }, buf);
        }
    }
}

// ---- traffic-light dot colors ----------------------------------------------

fn state_dot_color(state: AgentState) -> Color {
    match state {
        AgentState::Idle => Color::Rgb(158, 206, 106),   // green
        AgentState::Working => Color::Rgb(224, 175, 104), // yellow
        AgentState::Blocked => Color::Rgb(224, 175, 104), // yellow
        AgentState::Error => Color::Rgb(247, 118, 142),   // red
        AgentState::Unknown => Color::Gray,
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
