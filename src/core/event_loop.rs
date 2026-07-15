use crate::core::event::Command;
use crate::core::keybinding::DispatchResult;
use crate::core::state::AppState;
use crate::pty::session::PtyEvent;
use anyhow::Context;
use crossterm::event::{Event, KeyEventKind, KeyModifiers};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::sync::watch;

/// Runs the central async event loop — polls crossterm input, PTY events,
/// and manages prefix timeouts.
pub struct EventLoop;

impl EventLoop {
    /// Run the event loop until `AppState::quit_requested` is set.
    ///
    /// `render_tx` is notified on every state mutation so the render loop
    /// can redraw the UI.
    pub async fn run(
        state: Arc<Mutex<AppState>>,
        render_tx: watch::Sender<bool>,
    ) -> anyhow::Result<()> {
        // ---- crossterm input reader (blocking -> mpsc) --------------------
        let (input_tx, mut input_rx) = mpsc::unbounded_channel::<Event>();

        tokio::task::spawn_blocking(move || loop {
            if crossterm::event::poll(Duration::from_millis(10)).unwrap_or(false) {
                match crossterm::event::read() {
                    Ok(event) => {
                        if input_tx.send(event).is_err() {
                            break; // event loop dropped
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        // ---- spawn initial session ----------------------------------------
        let mut pty_rx = {
            let mut s = state.lock().expect("poisoned mutex");
            let shell = s.config.shell.clone();
            let id = s
                .sessions
                .spawn_inner(&shell)
                .context("failed to spawn initial session")?;
            s.active_session = Some(id);
            s.sessions
                .take_event_rx(id)
                .context("missing event receiver for initial session")?
        };

        // ---- main event loop ----------------------------------------------
        loop {
            // Build the prefix-timeout future BEFORE locking state.
            let timeout_dur = {
                let s = state.lock().expect("poisoned mutex");
                if s.quit_requested {
                    break;
                }
                s.prefix.as_ref().and_then(|p| {
                    let elapsed = p.start.elapsed();
                    let max = Duration::from_millis(s.config.prefix_timeout_ms);
                    if elapsed >= max {
                        Some(Duration::ZERO)
                    } else {
                        Some(max - elapsed)
                    }
                })
            };

            let timeout_fut = async {
                match timeout_dur {
                    Some(dur) => tokio::time::sleep(dur).await,
                    None => std::future::pending::<()>().await,
                }
            };

            tokio::select! {
                // ---- crossterm input ---------------------------------------
                Some(event) = input_rx.recv() => {
                    Self::handle_input_event(event, &state);
                }

                // ---- PTY output --------------------------------------------
                Some(pty_event) = pty_rx.recv() => {
                    Self::handle_pty_event(pty_event, &state);
                }

                // ---- prefix timeout ----------------------------------------
                () = timeout_fut => {
                    let mut s = state.lock().expect("poisoned mutex");
                    s.prefix = None;
                }
            }

            // Notify render
            let _ = render_tx.send(true);
        }

        Ok(())
    }

    // ---- event handlers ---------------------------------------------------

    fn handle_input_event(event: Event, state: &Arc<Mutex<AppState>>) {
        match event {
            Event::Key(key) => {
                if key.kind != KeyEventKind::Press {
                    return;
                }
                let mut s = state.lock().expect("poisoned mutex");
                let result = s.dispatch_key(key);

                match result {
                    DispatchResult::Command(cmd) => {
                        match cmd {
                            Command::NewSession => {
                                match s.spawn_session() {
                                    Ok(id) => {
                                        s.active_session = Some(id);
                                    }
                                    Err(e) => {
                                        eprintln!("failed to spawn session: {e}");
                                    }
                                }
                            }
                            Command::Quit => {
                                s.quit_requested = true;
                            }
                        }
                    }
                    DispatchResult::Consumed => {
                        // Key was swallowed as part of a prefix chord.
                    }
                    DispatchResult::Ignored => {
                        // Forward to the active PTY session.
                        if let Some(active_id) = s.active_session {
                            if let Some(bytes) = key_to_bytes(&key) {
                                let _ = s.sessions.forward_input(active_id, bytes);
                            }
                        }
                    }
                }
            }
            Event::Resize(cols, rows) => {
                let mut s = state.lock().expect("poisoned mutex");
                if let Some(active_id) = s.active_session {
                    let _ = s.sessions.resize(active_id, rows, cols);
                }
            }
            _ => {} // mouse, focus, paste — ignored for Phase 1
        }
    }

    fn handle_pty_event(event: PtyEvent, state: &Arc<Mutex<AppState>>) {
        match event {
            PtyEvent::Started(sid) => {
                let mut s = state.lock().expect("poisoned mutex");
                tracing::info!("session {sid} started");
                s.active_session = Some(sid);
            }
            PtyEvent::Output(data) => {
                let mut s = state.lock().expect("poisoned mutex");
                s.output_buffer.extend_from_slice(&data);
                // Keep the buffer from growing unbounded (scrollback).
                if s.output_buffer.len() > 100_000 {
                    let excess = s.output_buffer.len() - 100_000;
                    let new_start = s
                        .output_buffer
                        .iter()
                        .position(|&b| b == b'\n')
                        .map(|pos| pos + 1)
                        .unwrap_or(excess);
                    if new_start > 0 && new_start < s.output_buffer.len() {
                        s.output_buffer.drain(..new_start);
                    }
                }
            }
            PtyEvent::Error(msg) => {
                let mut s = state.lock().expect("poisoned mutex");
                let err_bytes = format!("\r\n[PTY ERROR] {msg}\r\n").into_bytes();
                s.output_buffer.extend_from_slice(&err_bytes);
            }
            PtyEvent::Exited(sid) => {
                let mut s = state.lock().expect("poisoned mutex");
                tracing::info!("session {sid} exited");
                let exit_msg = format!("\r\n[Session {sid} exited]\r\n").into_bytes();
                s.output_buffer.extend_from_slice(&exit_msg);
                // If the exited session was the active one, spawn a replacement.
                if s.active_session == Some(sid) {
                    match s.spawn_session() {
                        Ok(new_id) => {
                            s.active_session = Some(new_id);
                        }
                        Err(_) => {
                            s.quit_requested = true;
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Key → bytes conversion
// ---------------------------------------------------------------------------

/// Convert a crossterm [`KeyEvent`] into byte sequences suitable for
/// forwarding to a PTY (emulates what a real terminal would send).
pub fn key_to_bytes(key: &crossterm::event::KeyEvent) -> Option<Vec<u8>> {
    use crossterm::event::KeyCode;

    match key.code {
        KeyCode::Char(c) => match key.modifiers {
            KeyModifiers::NONE | KeyModifiers::SHIFT => Some(c.to_string().into_bytes()),
            KeyModifiers::CONTROL => {
                if c.is_ascii_lowercase() {
                    Some(vec![c as u8 - b'a' + 1])
                } else if c.is_ascii_uppercase() {
                    Some(vec![c as u8 - b'A' + 1])
                } else {
                    None
                }
            }
            _ => None,
        },
        KeyCode::Enter => Some(b"\r".to_vec()),
        KeyCode::Backspace => Some(b"\x08".to_vec()),
        KeyCode::Tab => Some(b"\t".to_vec()),
        KeyCode::Esc => Some(b"\x1b".to_vec()),
        KeyCode::Delete => Some(b"\x1b[3~".to_vec()),
        KeyCode::Up => Some(b"\x1b[A".to_vec()),
        KeyCode::Down => Some(b"\x1b[B".to_vec()),
        KeyCode::Right => Some(b"\x1b[C".to_vec()),
        KeyCode::Left => Some(b"\x1b[D".to_vec()),
        KeyCode::Home => Some(b"\x1b[H".to_vec()),
        KeyCode::End => Some(b"\x1b[F".to_vec()),
        KeyCode::PageUp => Some(b"\x1b[5~".to_vec()),
        KeyCode::PageDown => Some(b"\x1b[6~".to_vec()),
        _ => None,
    }
}
