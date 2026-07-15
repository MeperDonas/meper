use crate::core::state::AppState;
use crate::ui::widgets::status_bar::StatusBar;
use crate::ui::widgets::terminal_pane::TerminalPane;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::widgets::{StatefulWidget, Widget};
use std::sync::{Arc, Mutex};
use tokio::sync::watch;

/// Top-level ratatui widget that lays out the status bar and terminal pane.
pub struct AppWidget;

impl StatefulWidget for AppWidget {
    type State = AppState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let layout = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).split(area);

        StatusBar {
            prefix_active: state.prefix.is_some(),
        }
        .render(layout[0], buf);

        TerminalPane {
            buffer: state.output_buffer.clone(),
        }
        .render(layout[1], buf);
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
