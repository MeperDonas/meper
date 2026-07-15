// meper — Windows-native intelligent terminal multiplexer.
//
// Public modules exposed for integration tests and the binary entrypoint.

pub mod agent;
pub mod config;
pub mod core;
pub mod platform;
pub mod pty;
pub mod ui;

use crate::config::load_from_xdg;
use crate::core::state::AppState;
use crate::core::event_loop::EventLoop;
use crate::ui::render_loop;
use crossterm::execute;
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::sync::{Arc, Mutex};

/// Async entrypoint for the meper terminal multiplexer.
///
/// Call this from `main()` via a tokio runtime.
pub async fn run() -> anyhow::Result<()> {
    // Initialise tracing (warn+ by default; RUST_LOG overrides).
    tracing_subscriber::fmt::init();

    // ---- Config -----------------------------------------------------------
    let config = load_from_xdg().unwrap_or_default();

    // ---- Terminal setup ---------------------------------------------------
    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let terminal = Terminal::new(backend)?;

    // ---- Application state ------------------------------------------------
    let state = Arc::new(Mutex::new(AppState::new(config)));

    // ---- Notification channel: event-loop → render-loop -------------------
    let (render_tx, render_rx) = tokio::sync::watch::channel(false);

    // ---- Spawn render loop ------------------------------------------------
    let render_state = state.clone();
    let render_handle = tokio::spawn(async move {
        if let Err(e) = render_loop(render_state, terminal, render_rx).await {
            eprintln!("render loop error: {e}");
        }
    });

    // ---- Run event loop (blocks until quit) -------------------------------
    if let Err(e) = EventLoop::run(state, render_tx).await {
        eprintln!("event loop error: {e}");
    }

    // ---- Wait for render loop to drain ------------------------------------
    let _ = render_handle.await;

    // ---- Terminal cleanup -------------------------------------------------
    disable_raw_mode()?;
    execute!(std::io::stdout(), LeaveAlternateScreen)?;

    Ok(())
}
