//! Command-line interface for meper.
//!
//! Uses clap to provide subcommands: `server`, `client`, and `session`.
//! The default (no subcommand) runs in embedded mode (backward-compatible TUI).

use clap::{Parser, Subcommand};

/// meper — Windows-native intelligent terminal multiplexer.
///
/// Default mode (no subcommand) spawns an embedded server + client
/// for a single-session TUI identical to Phase 2 behaviour.
#[derive(Debug, Parser)]
#[command(name = "meper", version, about, long_about = None)]
pub struct Cli {
    /// Optional subcommand.
    #[command(subcommand)]
    pub command: Option<Commands>,
}

/// Available subcommands.
#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Start a headless server daemon.
    ///
    /// Spawns the meper server, binds a local named-pipe socket,
    /// and waits for client connections. PTYs persist when all
    /// clients disconnect.
    Server {
        /// Optional session name (defaults to "default").
        #[arg(short, long, default_value = "default")]
        session: String,
    },

    /// Connect to a running server and start the TUI.
    ///
    /// If a session name is provided, connects to that session's
    /// socket; otherwise uses the most recent session.
    Client {
        /// Optional session name to attach to.
        #[arg(short, long)]
        session: Option<String>,
    },

    /// Session management (list, attach, new, kill).
    #[command(subcommand)]
    Session(SessionCommands),
}

/// Subcommands under `meper session`.
#[derive(Debug, Subcommand)]
pub enum SessionCommands {
    /// List all known sessions.
    List,

    /// Attach to a named session.
    Attach {
        /// Session name to attach to.
        name: String,
    },

    /// Create a new named session.
    New {
        /// Session name for the new session.
        name: String,
    },

    /// Kill a running session.
    Kill {
        /// Session name to terminate.
        name: String,
    },
}

/// Parse CLI arguments and dispatch to the appropriate handler.
pub async fn run() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        None => {
            // Default: embedded mode (backward-compatible TUI).
            crate::run_embedded().await
        }
        Some(Commands::Server { session }) => {
            crate::run_server(&session).await
        }
        Some(Commands::Client { session }) => {
            crate::run_client(session.as_deref()).await
        }
        Some(Commands::Session(cmd)) => match cmd {
            SessionCommands::List => {
                crate::session_list().await
            }
            SessionCommands::Attach { name } => {
                crate::run_client(Some(&name)).await
            }
            SessionCommands::New { name } => {
                crate::session_new(&name).await
            }
            SessionCommands::Kill { name } => {
                crate::session_kill(&name).await
            }
        },
    }
}
