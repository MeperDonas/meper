//! Client-side TUI that connects to a meper server via RPC over local socket.
//!
//! The client opens a named pipe connection, reads RPC events from the
//! server, updates a local `ClientState` mirror, and notifies the render
//! loop for each state change.

pub mod rpc;
pub mod state;

use anyhow::Context;
use interprocess::local_socket::prelude::*;
use interprocess::local_socket::{Name, ToFsName};
use std::io::{BufRead, BufReader};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::client::state::{ClientState, RpcEvent};

/// Maximum reconnection attempts when server connection is lost.
const MAX_RECONNECT_ATTEMPTS: u32 = 3;
/// Interval between reconnection attempts.
const RECONNECT_INTERVAL_MS: u64 = 1000;

/// The meper TUI client.
///
/// Connects to a meper server via named pipe, receives RPC events,
/// updates a local `ClientState` mirror, and notifies the render loop
/// after each state change via a `watch::Sender`.
#[allow(dead_code)]
pub struct MeperClient {
    state: Arc<RwLock<ClientState>>,
    socket_path: String,
}

impl MeperClient {
    /// Create a new client targeting a server socket.
    pub fn new(socket_path: &str) -> Self {
        Self {
            state: Arc::new(RwLock::new(ClientState::new())),
            socket_path: socket_path.to_string(),
        }
    }

    /// Return the client's state handle (for render loop access).
    pub fn state_handle(&self) -> Arc<RwLock<ClientState>> {
        self.state.clone()
    }

    /// Connect to the server and read events in a blocking loop.
    ///
    /// Must be called from within `tokio::task::spawn_blocking`.
    /// Uses `Handle::block_on` to access async `RwLock` state.
    ///
    /// `render_tx` is notified after every state change.
    pub fn run_blocking(
        socket_path: &str,
        state: Arc<RwLock<ClientState>>,
        render_tx: tokio::sync::watch::Sender<bool>,
    ) -> anyhow::Result<()> {
        let pipe_name = if socket_path.starts_with("\\\\.\\pipe\\") {
            socket_path.to_string()
        } else {
            format!("\\\\.\\pipe\\{}", socket_path)
        };

        let handle = tokio::runtime::Handle::current();
        let mut attempts = 0;

        loop {
            let name: Name = pipe_name
                .as_str()
                .to_fs_name::<interprocess::os::windows::local_socket::NamedPipe>()
                .context("invalid socket path")?;

            match LocalSocketStream::connect(name) {
                Ok(mut stream) => {
                    attempts = 0;
                    {
                        handle.block_on(async {
                            let mut s = state.write().await;
                            s.connected = true;
                        });
                        let _ = render_tx.send(true);
                    }

                    tracing::info!("connected to server at {}", pipe_name);

                    // Read events line by line.
                    let mut reader = BufReader::new(&mut stream);
                    let mut line = String::new();

                    loop {
                        line.clear();
                        match reader.read_line(&mut line) {
                            Ok(0) => break, // EOF
                            Ok(_) => {
                                let trimmed = line.trim();
                                if trimmed.is_empty() {
                                    continue;
                                }

                                match serde_json::from_str::<RpcEvent>(trimmed) {
                                    Ok(event) => {
                                        handle.block_on(async {
                                            let mut s = state.write().await;
                                            s.apply_event(&event);
                                        });
                                        let _ = render_tx.send(true);
                                    }
                                    Err(e) => {
                                        tracing::warn!(
                                            "failed to parse event: {} — raw: {}",
                                            e,
                                            trimmed
                                        );
                                    }
                                }
                            }
                            Err(e) => {
                                tracing::error!("read error: {}", e);
                                break;
                            }
                        }
                    }
                }
                Err(e) => {
                    tracing::error!("connection failed: {}", e);
                }
            }

            // Mark disconnected.
            handle.block_on(async {
                let mut s = state.write().await;
                s.connected = false;
            });
            let _ = render_tx.send(true);

            // Reconnect logic.
            attempts += 1;
            if attempts > MAX_RECONNECT_ATTEMPTS {
                tracing::error!("max reconnect attempts reached; exiting");
                break;
            }

            tracing::info!(
                "reconnecting in {}ms (attempt {}/{})",
                RECONNECT_INTERVAL_MS,
                attempts,
                MAX_RECONNECT_ATTEMPTS
            );
            std::thread::sleep(std::time::Duration::from_millis(RECONNECT_INTERVAL_MS));
        }

        Ok(())
    }
}
