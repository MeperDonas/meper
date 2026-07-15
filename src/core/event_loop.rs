use crate::core::event::Command;
use crate::core::keybinding::DispatchResult;
use crate::core::pane_state::{PaneId, PaneState};
use crate::core::state::AppState;
use crate::pty::session::PtyEvent;
use anyhow::Context;
use crossterm::event::{Event, KeyEventKind, KeyModifiers};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::sync::watch;

/// Runs the central async event loop — polls crossterm input, PTY events,
/// and manages prefix timeouts. All mutations flow through `AppState`;
/// the render loop is notified after every state change.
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

        // ---- merged PTY event channel ------------------------------------
        // Each pane's PTY receiver is forwarded to this single channel
        // so the main loop can select! on one PTY branch regardless of
        // how many panes exist.
        let (merged_pty_tx, mut merged_pty_rx) =
            mpsc::unbounded_channel::<(PaneId, PtyEvent)>();

        // ---- spawn initial session ----------------------------------------
        {
            let mut s = state.lock().expect("poisoned mutex");
            let shell = s.config.shell.clone();

            // Spawn PTY through SessionManager
            let id = s
                .sessions
                .spawn_inner(&shell)
                .context("failed to spawn initial session")?;

            // Create corresponding PaneState
            let pane = PaneState::new(id, shell.clone());
            s.add_pane(pane);
            s.active_pane = Some(id);

            // Take the event receiver and forward to merged channel
            if let Some(rx) = s.sessions.take_event_rx(id) {
                let tx = merged_pty_tx.clone();
                tokio::spawn(Self::forward_pty_events(id, rx, tx));
            }
        }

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

                // ---- PTY output (merged from all panes) --------------------
                Some((pane_id, pty_event)) = merged_pty_rx.recv() => {
                    Self::handle_pty_event(pane_id, pty_event, &state, &merged_pty_tx);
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

    // ---- PTY forwarding task -----------------------------------------------

    /// Spawned per pane: reads PTY events and forwards them to the merged
    /// channel with the associated `PaneId`.
    async fn forward_pty_events(
        pane_id: PaneId,
        mut rx: tokio::sync::mpsc::UnboundedReceiver<PtyEvent>,
        tx: tokio::sync::mpsc::UnboundedSender<(PaneId, PtyEvent)>,
    ) {
        while let Some(event) = rx.recv().await {
            if tx.send((pane_id, event)).is_err() {
                break;
            }
        }
    }

    // ---- event handlers ---------------------------------------------------

    fn handle_input_event(event: Event, state: &Arc<Mutex<AppState>>) {
        match event {
            Event::Key(key) => {
                if key.kind != KeyEventKind::Press {
                    return;
                }

                // If palette is open, handle keys specially (Phase 2D will
                // wire the actual palette input handling).
                {
                    let s = state.lock().expect("poisoned mutex");
                    if s.palette_open {
                        // For now, Escape closes the palette; other keys
                        // are consumed. Phase 2D will add text input.
                        if key.code == crossterm::event::KeyCode::Esc {
                            drop(s);
                            let mut s = state.lock().expect("poisoned mutex");
                            s.palette_open = false;
                        }
                        return;
                    }
                }

                let (command, should_forward) = {
                    let mut s = state.lock().expect("poisoned mutex");
                    let result = s.dispatch_key(key);
                    match result {
                        DispatchResult::Command(cmd) => (Some(cmd), false),
                        DispatchResult::Consumed => (None, false),
                        DispatchResult::Ignored => (None, true),
                    }
                };

                if let Some(cmd) = command {
                    Self::execute_command(cmd, state, &key);
                } else if should_forward {
                    let mut s = state.lock().expect("poisoned mutex");
                    if let Some(active_id) = s.active_pane {
                        if let Some(bytes) = key_to_bytes(&key) {
                            let _ = s.sessions.forward_input(active_id, bytes);
                        }
                    }
                }
            }
            Event::Resize(cols, rows) => {
                let mut s = state.lock().expect("poisoned mutex");
                // Resize all active panes.
                let ids: Vec<PaneId> = s.pane_tree.iter().map(|p| p.id).collect();
                for id in ids {
                    let _ = s.sessions.resize(id, rows, cols);
                }
            }
            _ => {} // mouse, focus, paste — ignored for Phase 2
        }
    }

    fn execute_command(cmd: Command, state: &Arc<Mutex<AppState>>, _key: &crossterm::event::KeyEvent) {
        match cmd {
            Command::NewSession => {
                let mut s = state.lock().expect("poisoned mutex");
                let shell = s.config.shell.clone();
                match s.sessions.spawn_inner(&shell) {
                    Ok(id) => {
                        let pane = PaneState::new(id, shell);
                        s.add_pane(pane);
                        s.active_pane = Some(id);
                    }
                    Err(e) => {
                        tracing::error!("failed to spawn session: {e}");
                    }
                }
            }
            Command::Quit => {
                let mut s = state.lock().expect("poisoned mutex");
                s.quit_requested = true;
            }
            Command::ClosePane => {
                let mut s = state.lock().expect("poisoned mutex");
                if let Some(active_id) = s.active_pane {
                    if s.pane_tree.len() <= 1 {
                        // Last pane — quit.
                        s.quit_requested = true;
                    } else {
                        let _ = s.sessions.kill(active_id);
                        s.remove_pane(active_id);
                    }
                }
            }
            Command::SplitHorizontal => {
                let mut s = state.lock().expect("poisoned mutex");
                if let Some(_active_id) = s.active_pane {
                    let shell = s.config.shell.clone();
                    match s.sessions.spawn_inner(&shell) {
                        Ok(new_id) => {
                            let pane = PaneState::new(new_id, shell);
                            s.add_pane(pane);
                            s.active_pane = Some(new_id);
                        }
                        Err(e) => {
                            tracing::error!("failed to spawn split pane: {e}");
                        }
                    }
                }
            }
            Command::SplitVertical => {
                let mut s = state.lock().expect("poisoned mutex");
                if let Some(_active_id) = s.active_pane {
                    let shell = s.config.shell.clone();
                    match s.sessions.spawn_inner(&shell) {
                        Ok(new_id) => {
                            let pane = PaneState::new(new_id, shell);
                            s.add_pane(pane);
                            s.active_pane = Some(new_id);
                        }
                        Err(e) => {
                            tracing::error!("failed to spawn split pane: {e}");
                        }
                    }
                }
            }
            Command::NavigateLeft | Command::NavigateRight | Command::NavigateUp | Command::NavigateDown => {
                let mut s = state.lock().expect("poisoned mutex");
                // For now, cycle through panes linearly. The proper tree-based
                // navigation lands in Phase 2B.
                if s.pane_tree.len() <= 1 {
                    return;
                }
                if let Some(current) = s.active_pane {
                    let current_idx = s
                        .pane_tree
                        .iter()
                        .position(|p| p.id == current)
                        .unwrap_or(0);
                    let next_idx = if matches!(cmd, Command::NavigateLeft | Command::NavigateUp) {
                        if current_idx == 0 {
                            s.pane_tree.len() - 1
                        } else {
                            current_idx - 1
                        }
                    } else {
                        (current_idx + 1) % s.pane_tree.len()
                    };
                    s.active_pane = Some(s.pane_tree[next_idx].id);
                }
            }
            Command::ToggleSidebar => {
                let mut s = state.lock().expect("poisoned mutex");
                s.sidebar_visible = !s.sidebar_visible;
            }
            Command::OpenPalette => {
                let mut s = state.lock().expect("poisoned mutex");
                s.palette_open = true;
            }
            Command::ResizeIncrease | Command::ResizeDecrease => {
                // Full resize logic lands in Phase 2B with PaneTree.
                // For now, no-op.
            }
        }
    }

    fn handle_pty_event(
        pane_id: PaneId,
        event: PtyEvent,
        state: &Arc<Mutex<AppState>>,
        _merged_pty_tx: &mpsc::UnboundedSender<(PaneId, PtyEvent)>,
    ) {
        match event {
            PtyEvent::Started(sid) => {
                let mut s = state.lock().expect("poisoned mutex");
                let pid = PaneId(sid);
                tracing::info!("session {sid} started (pane {pane_id:?})");
                if s.active_pane.is_none() {
                    s.active_pane = Some(pid);
                }
            }
            PtyEvent::Output(data) => {
                let mut s = state.lock().expect("poisoned mutex");
                s.append_output(pane_id, &data);
            }
            PtyEvent::Error(msg) => {
                let mut s = state.lock().expect("poisoned mutex");
                let err_bytes = format!("\r\n[PTY ERROR] {msg}\r\n").into_bytes();
                s.append_output(pane_id, &err_bytes);
            }
            PtyEvent::Exited(sid) => {
                let mut s = state.lock().expect("poisoned mutex");
                tracing::info!("session {sid} exited (pane {pane_id:?})");
                let exit_msg = format!("\r\n[Session {sid} exited]\r\n").into_bytes();
                s.append_output(pane_id, &exit_msg);

                // If the exited session was the active one, switch to another
                // pane or quit if it was the last one.
                if s.active_pane == Some(pane_id) {
                    let _ = s.sessions.kill(pane_id);
                    s.remove_pane(pane_id);
                    if s.pane_tree.is_empty() {
                        s.quit_requested = true;
                    }
                } else {
                    // Non-active pane exited — just clean it up.
                    let _ = s.sessions.kill(pane_id);
                    s.remove_pane(pane_id);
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
