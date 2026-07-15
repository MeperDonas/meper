use crate::core::pane_state::{Agent, AgentState};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::Widget;

/// Renders the bottom status bar showing session info, pane count,
/// agent status, and prefix state.
pub struct StatusBar {
    /// Whether the prefix key (Ctrl+a) is currently active.
    pub prefix_active: bool,
    /// Total number of panes.
    pub pane_count: usize,
    /// Active agent name (if any in the focused pane).
    pub active_agent: Option<Agent>,
    /// Active agent state.
    pub active_agent_state: AgentState,
    /// Session name (currently hardcoded).
    pub session_name: &'static str,
}

impl Widget for StatusBar {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let bg = if self.prefix_active { Color::Yellow } else { Color::DarkGray };
        let fg = if self.prefix_active { Color::Black } else { Color::White };

        let base_style = Style::default().fg(fg).bg(bg);

        // Agent icon + state for the active pane.
        let agent_str = match (&self.active_agent, self.active_agent_state) {
            (Some(Agent::Shell), AgentState::Idle) => "$ ",
            (Some(Agent::Shell), AgentState::Working) => "$ ...",
            (Some(Agent::TestRunner), AgentState::Working) => "T ...",
            (Some(Agent::TestRunner), AgentState::Blocked) => "T !",
            (Some(Agent::TestRunner), AgentState::Error) => "T x",
            (Some(Agent::Git), AgentState::Working) => "G ...",
            (Some(Agent::BuildTool), AgentState::Working) => "B ...",
            (Some(Agent::BuildTool), AgentState::Error) => "B x",
            (Some(Agent::Node), AgentState::Working) => "N ...",
            (Some(Agent::Node), AgentState::Error) => "N x",
            (Some(Agent::Python), AgentState::Working) => "P ...",
            (Some(Agent::Python), AgentState::Error) => "P x",
            (Some(Agent::Rust), AgentState::Working) => "R ...",
            (Some(Agent::Rust), AgentState::Error) => "R x",
            (Some(Agent::Docker), AgentState::Working) => "D ...",
            (Some(Agent::Ssh), AgentState::Working) => "S ...",
            (Some(_), AgentState::Idle) => ".",
            _ => "",
        };

        let left = if self.prefix_active {
            format!(" {} | PREFIX | {} panes {}", self.session_name, self.pane_count, agent_str)
        } else {
            format!(" {} | Ctrl+a | {} panes {}", self.session_name, self.pane_count, agent_str)
        };

        // Pad or truncate to fill the area width.
        let display = if left.len() > area.width as usize {
            left[..area.width as usize].to_string()
        } else {
            format!("{}{}", left, " ".repeat(area.width as usize - left.len()))
        };

        Line::styled(display, base_style).render(area, buf);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    #[test]
    fn renders_branding_in_normal_mode() {
        let area = Rect::new(0, 0, 30, 1);
        let mut buf = Buffer::empty(area);

        StatusBar {
            prefix_active: false,
            pane_count: 1,
            active_agent: None,
            active_agent_state: AgentState::Unknown,
            session_name: "meper",
        }
        .render(area, &mut buf);

        let rendered: String = (0..area.width)
            .map(|x| buf.cell((x, 0)).map(|c| c.symbol()).unwrap_or(" "))
            .collect::<Vec<_>>()
            .join("");

        assert!(rendered.contains("meper"), "status bar should contain 'meper', got: '{rendered}'");
        assert!(
            rendered.contains("Ctrl+a"),
            "status bar should show Ctrl+a hint, got: '{rendered}'"
        );
        assert!(
            rendered.contains("1 panes"),
            "status bar should show pane count, got: '{rendered}'"
        );
    }

    #[test]
    fn renders_prefix_mode() {
        let area = Rect::new(0, 0, 30, 1);
        let mut buf = Buffer::empty(area);

        StatusBar {
            prefix_active: true,
            pane_count: 2,
            active_agent: Some(Agent::Shell),
            active_agent_state: AgentState::Idle,
            session_name: "meper",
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
        assert!(rendered.contains("2 panes"), "status bar should show 2 panes, got: '{rendered}'");
    }
}
