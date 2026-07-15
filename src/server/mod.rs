//! Headless server that owns PTY sessions and exposes an RPC socket.

use anyhow::Context;
use interprocess::local_socket::prelude::*;
use interprocess::local_socket::{ListenerOptions, Name, ToFsName};
use std::io::{BufRead, BufReader, Write};
use std::sync::Arc;
use tokio::sync::broadcast;
use tokio::sync::mpsc;
use tokio::sync::RwLock;

use crate::core::pane_state::PaneId;
use crate::core::state::AppState;
use crate::pty::session::PtyEvent;

pub mod event_loop;
pub mod rpc;

/// The meper headless server.
///
/// Owns the application state (via `Arc<RwLock<AppState>>`), a local socket
/// listener, and an event broadcast channel. Runs an accept loop that spawns
/// per-client handler tasks.
pub struct MeperServer {
    state: Arc<RwLock<AppState>>,
    event_broadcast: broadcast::Sender<String>,
    next_client_id: usize,
}

impl MeperServer {
    /// Create a new server with shared state and an event broadcast channel.
    pub fn new(state: Arc<RwLock<AppState>>) -> Self {
        let (broadcast_tx, _) = broadcast::channel::<String>(64);
        Self {
            state,
            event_broadcast: broadcast_tx,
            next_client_id: 0,
        }
    }

    /// Return a clone of the broadcast sender for subscribing new clients.
    pub fn broadcast_sender(&self) -> broadcast::Sender<String> {
        self.event_broadcast.clone()
    }

    /// Run the accept loop: bind to `socket_path`, accept connections,
    /// and spawn per-client handler tasks.
    ///
    /// This function blocks indefinitely. Call it from a dedicated thread
    /// via `tokio::task::spawn_blocking`.
    pub fn run_blocking(
        &mut self,
        socket_path: &str,
        merged_pty_tx: mpsc::UnboundedSender<(PaneId, PtyEvent)>,
    ) -> anyhow::Result<()> {
        let pipe_name = if socket_path.starts_with("\\\\.\\pipe\\") {
            socket_path.to_string()
        } else {
            format!("\\\\.\\pipe\\{}", socket_path)
        };

        let name: Name = pipe_name
            .as_str()
            .to_fs_name::<interprocess::os::windows::local_socket::NamedPipe>()
            .context("invalid socket path")?;

        let opts = ListenerOptions::new().name(name);
        let listener = opts.create_sync().context("failed to bind socket")?;

        tracing::info!("server listening on {}", pipe_name);

        for stream_result in listener.incoming() {
            match stream_result {
                Ok(stream) => {
                    let client_id = self.next_client_id;
                    self.next_client_id += 1;

                    let state = self.state.clone();
                    let merged_pty_tx = merged_pty_tx.clone();
                    let event_tx = self.event_broadcast.clone();

                    tracing::info!("client {} connected", client_id);

                    // Spawn a blocking task for this client.
                    tokio::task::spawn_blocking(move || {
                        if let Err(e) = Self::handle_client(
                            client_id, stream, state, event_tx, merged_pty_tx,
                        ) {
                            tracing::error!("client {} error: {}", client_id, e);
                        }
                    });
                }
                Err(e) => {
                    tracing::error!("accept error: {}", e);
                }
            }
        }

        Ok(())
    }

    /// Handle a single client connection.
    ///
    /// Reads newline-delimited JSON-RPC requests from the socket,
    /// dispatches them via `rpc::handle_request`, and writes responses back.
    /// Uses `tokio::runtime::Handle::block_on` to access async RwLock state
    /// from the blocking thread.
    fn handle_client(
        client_id: usize,
        mut stream: LocalSocketStream,
        state: Arc<RwLock<AppState>>,
        _event_tx: broadcast::Sender<String>,
        merged_pty_tx: mpsc::UnboundedSender<(PaneId, PtyEvent)>,
    ) -> anyhow::Result<()> {
        let mut reader = BufReader::new(&mut stream);
        let handle = tokio::runtime::Handle::current();
        let mut line = String::new();

        loop {
            line.clear();
            let n = reader.read_line(&mut line)?;
            if n == 0 {
                tracing::info!("client {} disconnected (EOF)", client_id);
                break;
            }

            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            // Process the request using block_on to access async state.
            let response = handle.block_on(rpc::handle_request(
                trimmed,
                &state,
                &merged_pty_tx,
            ));

            // Write response back to the socket.
            if let Some(resp) = response {
                let inner = reader.get_mut();
                writeln!(inner, "{}", resp)?;
                inner.flush()?;
            }
        }

        Ok(())
    }

    /// Broadcast a JSON-RPC event string to all subscribers.
    /// Events are sent via the broadcast channel; clients receive them
    /// through background event-forwarding tasks.
    pub fn broadcast_event(&self, event_json: &str) {
        let _ = self.event_broadcast.send(event_json.to_string());
    }
}
