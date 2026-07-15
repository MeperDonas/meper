// meper — Windows-native intelligent terminal multiplexer.
//
// Public modules exposed for integration tests and the binary entrypoint.

pub mod agent;
pub mod cli;
pub mod config;
pub mod core;
pub mod platform;
pub mod pty;
pub mod session;
pub mod ui;

// Server and client modules — Phase 3 foundation.
pub mod client;
pub mod server;

use crate::config::load_from_xdg;
use crate::core::event_loop::EventLoop;
use crate::core::state::AppState;
use crate::ui::render_loop;
use anyhow::Context;
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use crossterm::event::EnableMouseCapture;
use crossterm::event::DisableMouseCapture;
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use std::sync::Arc;
use tokio::sync::RwLock;

/// Async entrypoint for the meper terminal multiplexer.
///
/// Call this from `main()` via a tokio runtime.
/// Kept for backward compatibility — prefers `cli::run()`.
#[allow(dead_code)]
pub async fn run() -> anyhow::Result<()> {
    run_embedded().await
}

/// Embedded mode: spawn server as a background tokio task + TUI client.
/// This is the default mode when `meper` is run with no subcommand.
/// Produces identical UI to Phase 2.
pub async fn run_embedded() -> anyhow::Result<()> {
    // Initialise tracing (warn+ by default; RUST_LOG overrides).
    tracing_subscriber::fmt::init();

    // ---- Config -----------------------------------------------------------
    let config = load_from_xdg().unwrap_or_default();

    // ---- Terminal setup ---------------------------------------------------
    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let terminal = Terminal::new(backend)?;

    // ---- Application state ------------------------------------------------
    let state = Arc::new(RwLock::new(AppState::new(config)));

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
    if let Err(e) = EventLoop::run(state, render_tx, None).await {
        eprintln!("event loop error: {e}");
    }

    // ---- Wait for render loop to drain ------------------------------------
    let _ = render_handle.await;

    // ---- Terminal cleanup -------------------------------------------------
    disable_raw_mode()?;
    execute!(std::io::stdout(), LeaveAlternateScreen, DisableMouseCapture)?;

    Ok(())
}

/// Start a headless server daemon (Phase 3).
#[allow(dead_code)]
pub async fn run_server(session_name: &str) -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();
    tracing::info!("starting meper server (session: {})", session_name);

    // Resolve data directory for session registry.
    let data_dir = directories::ProjectDirs::from("", "", "meper")
        .map(|d| d.data_dir().to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from(".meper"));

    let registry = session::SessionRegistry::new(&data_dir);
    let _ = registry.create(session_name).context("failed to create session")?;
    let socket_path = registry.socket_path_for(session_name)?;

    println!("meper server started");
    println!("  session: {}", session_name);
    println!("  socket:  {}", socket_path);

    // TODO Phase 2: server accept loop.
    // For now, keep running until Ctrl+C.
    tokio::signal::ctrl_c().await?;

    registry.mark_stopped(session_name)?;
    println!("server stopped");
    Ok(())
}

/// Connect to a running server and start the TUI client (Phase 3).
#[allow(dead_code)]
pub async fn run_client(session_name: Option<&str>) -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    let name = session_name.unwrap_or("default");
    tracing::info!("connecting to session '{}'", name);

    // Resolve data directory for session registry.
    let data_dir = directories::ProjectDirs::from("", "", "meper")
        .map(|d| d.data_dir().to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from(".meper"));

    let registry = session::SessionRegistry::new(&data_dir);
    let socket_path = match registry.socket_path_for(name) {
        Ok(path) => path,
        Err(_) => {
            // Fallback to deterministic path.
            #[cfg(windows)]
            {
                format!("\\\\.\\pipe\\meper-{}", name)
            }
            #[cfg(not(windows))]
            {
                format!("/tmp/meper-{}", name)
            }
        }
    };

    println!("meper client connecting to {}", socket_path);
    // TODO Phase 2: connect to server via interprocess, start TUI from server events.

    Ok(())
}

/// List all known sessions to stdout (Phase 3).
#[allow(dead_code)]
pub async fn session_list() -> anyhow::Result<()> {
    let data_dir = directories::ProjectDirs::from("", "", "meper")
        .map(|d| d.data_dir().to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from(".meper"));

    let registry = session::SessionRegistry::new(&data_dir);
    let sessions = registry.list().context("failed to list sessions")?;

    if sessions.is_empty() {
        println!("No sessions.");
    } else {
        println!("{:<20} {:<10} {:<20}", "NAME", "STATUS", "CREATED");
        println!("{}", "-".repeat(50));
        for s in &sessions {
            println!(
                "{:<20} {:<10} {}",
                s.name,
                format!("{:?}", s.status).to_lowercase(),
                s.created_at.format("%Y-%m-%d %H:%M:%S")
            );
        }
    }
    Ok(())
}

/// Create a new named session (Phase 3).
#[allow(dead_code)]
pub async fn session_new(name: &str) -> anyhow::Result<()> {
    let data_dir = directories::ProjectDirs::from("", "", "meper")
        .map(|d| d.data_dir().to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from(".meper"));

    let registry = session::SessionRegistry::new(&data_dir);
    let manifest = registry.create(name).context("failed to create session")?;
    println!("Session '{}' created.", manifest.name);
    println!("  Socket: {}", manifest.socket_path);
    Ok(())
}

/// Kill a named session (Phase 3).
#[allow(dead_code)]
pub async fn session_kill(name: &str) -> anyhow::Result<()> {
    let data_dir = directories::ProjectDirs::from("", "", "meper")
        .map(|d| d.data_dir().to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from(".meper"));

    let registry = session::SessionRegistry::new(&data_dir);
    registry.kill(name).context("failed to kill session")?;
    println!("Session '{}' killed.", name);
    Ok(())
}
