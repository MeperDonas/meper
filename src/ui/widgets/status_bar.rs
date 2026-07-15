use crate::core::pane_state::{Agent, AgentState};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::Widget;

/// Renders the bottom status bar with segmented design.
///
/// Layout: " meper | 3 panes | ● Shell | Ctrl+a "
/// Uses "|" (U+2502) as segment separator.
/// Prefix mode: yellow background, black text.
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
        let bg = if self.prefix_active { Color::Rgb(224, 175, 104) } else { Color::Rgb(22, 22, 30) };
        let fg = if self.prefix_active { Color::Black } else { Color::Rgb(192, 202, 245) };
        let sep = "\u{2502}"; // │

        let base_style = Style::default().fg(fg).bg(bg);

        // Agent dot from theme colors.
        let dot_color = match self.active_agent_state {
            AgentState::Idle => Color::Rgb(158, 206, 106),
            AgentState::Working => Color::Rgb(224, 175, 104),
            AgentState::Blocked => Color::Rgb(224, 175, 104),
            AgentState::Error => Color::Rgb(247, 118, 142),
            AgentState::Unknown => Color::Gray,
        };

        // Agent icon.
        let agent_str = match (&self.active_agent, self.active_agent_state) {
            (Some(Agent::Shell), AgentState::Idle) => "$",
            (Some(Agent::Shell), AgentState::Working) => "$",
            (Some(Agent::TestRunner), _) => "T",
            (Some(Agent::Git), _) => "G",
            (Some(Agent::BuildTool), _) => "B",
            (Some(Agent::Node), _) => "N",
            (Some(Agent::Python), _) => "P",
            (Some(Agent::Rust), _) => "R",
            (Some(Agent::Docker), _) => "D",
            (Some(Agent::Ssh), _) => "S",
            _ => "",
        };

        let dot_segment = if self.active_agent.is_some()
            && self.active_agent != Some(Agent::Unknown)
        {
            format!(" {sep} ● {agent_str} ")
        } else {
            String::new()
        };

        let key_hint = if self.prefix_active {
            "PREFIX".to_string()
        } else {
            "Ctrl+a".to_string()
        };

        let left = format!(
            " {name} {sep} {count} panes{dot}{sep} {key} ",
            name = self.session_name,
            sep = sep,
            count = self.pane_count,
            dot = dot_segment,
            key = key_hint,
        );

        // Pad or truncate to fill the area width.
        let display = if left.len() > area.width as usize {
            left[..area.width as usize].to_string()
        } else {
            format!("{}{}", left, " ".repeat(area.width as usize - left.len()))
        };

        // Render with base style, then overlay the dot with its color.
        Line::styled(&display, base_style).render(area, buf);

        // Overlay the agent dot with its traffic-light color.
        if !dot_segment.is_empty() {
            // Find the dot position in the rendered string.
            if let Some(dot_pos) = display.find('\u{25CF}') {
                let x = area.x + dot_pos as u16;
                if x < area.x + area.width {
                    for dy in 0..area.height {
                        if let Some(cell) = buf.cell_mut((x, area.y + dy)) {
                            cell.set_style(
                                Style::default().fg(dot_color).bg(bg).add_modifier(
                                    ratatui::style::Modifier::empty(),
                                ),
                            );
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    #[test]
    fn renders_branding_in_normal_mode() {
        let area = Rect::new(0, 0, 40, 1);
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
        let area = Rect::new(0, 0, 40, 1);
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
