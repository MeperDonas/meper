//! Server-side event loop.
//!
//! Owns PTY I/O and agent detection. Broadcasts RPC events to connected
//! clients after state mutations. The core event loop was relocated here
//! from `src/core/event_loop.rs`; that file now re-exports.
//!
//! ## RPC Broadcast
//!
//! When `broadcast_tx` is `Some`, state mutations produce JSON-RPC event
//! notifications sent to all connected clients via the broadcast channel.

use crate::agent::DetectionChain;
use crate::core::event::Command;
use crate::core::keybinding::DispatchResult;
use crate::core::pane_state::{PaneId, PaneState};
use crate::core::state::AppState;
use crate::pty::session::PtyEvent;
use crate::server::rpc;
use anyhow::Context;
use crossterm::event::{Event, KeyEventKind, KeyModifiers, MouseEventKind};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;
use tokio::sync::mpsc;

/// Runs the server-side event loop — polls PTY events and crossterm input,
/// manages prefix timeouts, and broadcasts state changes via RPC.
///
/// When a `broadcast_tx` is provided, all state mutations produce JSON-RPC
/// event notifications for connected clients.
pub struct EventLoop;

impl EventLoop {
    /// Run the event loop until `AppState::quit_requested` is set.
    ///
    /// - `state`: shared application state (RwLock).
    /// - `render_tx`: notified after every state mutation.
    /// - `broadcast_tx`: if Some, JSON-RPC events are sent here.
    pub async fn run(
        state: Arc<RwLock<AppState>>,
        render_tx: tokio::sync::watch::Sender<bool>,
        broadcast_tx: Option<tokio::sync::broadcast::Sender<String>>,
    ) -> anyhow::Result<()> {
        // ---- crossterm input reader (blocking -> mpsc) --------------------
        let (input_tx, mut input_rx) = mpsc::unbounded_channel::<Event>();

        tokio::task::spawn_blocking(move || {
            loop {
                if crossterm::event::poll(Duration::from_millis(10)).unwrap_or(false) {
                    match crossterm::event::read() {
                        Ok(event) => {
                            if input_tx.send(event).is_err() {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
            }
        });

        // ---- merged PTY event channel ------------------------------------
        let (merged_pty_tx, mut merged_pty_rx) = mpsc::unbounded_channel::<(PaneId, PtyEvent)>();

        // ---- spawn initial session ----------------------------------------
        {
            let mut s = state.write().await;
            let shell = s.config.shell.clone();
            let id = s.sessions.spawn_inner(&shell).context("failed to spawn initial session")?;

            let pane = PaneState::new(id, shell.clone());
            s.add_pane(pane);

            if let Some(rx) = s.sessions.take_event_rx(id) {
                let tx = merged_pty_tx.clone();
                tokio::spawn(Self::forward_pty_events(id, rx, tx));
            }

            Self::spawn_detection_task(state.clone(), id, render_tx.clone(), broadcast_tx.clone());
        }

        // ---- main event loop ----------------------------------------------
        loop {
            let timeout_dur = {
                let s = state.read().await;
                if s.quit_requested {
                    break;
                }
                s.prefix.as_ref().map(|p| {
                    let elapsed = p.start.elapsed();
                    let max = Duration::from_millis(s.config.prefix_timeout_ms);
                    if elapsed >= max { Duration::ZERO } else { max - elapsed }
                })
            };

            let timeout_fut = async {
                match timeout_dur {
                    Some(dur) => tokio::time::sleep(dur).await,
                    None => std::future::pending::<()>().await,
                }
            };

            tokio::select! {
                Some(event) = input_rx.recv() => {
                    Self::handle_input_event(
                        event, &state, &render_tx, &merged_pty_tx, &broadcast_tx,
                    ).await;
                }

                Some((pane_id, pty_event)) = merged_pty_rx.recv() => {
                    Self::handle_pty_event(
                        pane_id, pty_event, &state, &merged_pty_tx, &broadcast_tx,
                    ).await;
                }

                () = timeout_fut => {
                    let mut s = state.write().await;
                    s.prefix = None;
                }
            }

            let _ = render_tx.send(true);
        }

        // ---- broadcast shutdown --------------------------------------------
        if let Some(ref tx) = broadcast_tx {
            let _ = tx.send(rpc::server_shutdown_event("user requested"));
        }

        Ok(())
    }

    // ---- PTY forwarding ---------------------------------------------------

    /// Spawned per pane: reads PTY events and forwards them to the merged
    /// channel with the associated `PaneId`.
    pub async fn forward_pty_events(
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

    // ---- Agent detection --------------------------------------------------

    /// Spawn a background detection task for `pane_id`.
    ///
    /// Polls PTY scrollback every 300ms and updates the agent state.
    /// Broadcasts `agent.state_changed` events if a broadcast channel is set.
    pub fn spawn_detection_task(
        state: Arc<RwLock<AppState>>,
        pane_id: PaneId,
        render_tx: tokio::sync::watch::Sender<bool>,
        broadcast_tx: Option<tokio::sync::broadcast::Sender<String>>,
    ) {
        use crate::agent::ConfidenceTracker;
        tokio::spawn(async move {
            let detector = DetectionChain::default_chain();
            let mut tracker = ConfidenceTracker::new();
            let mut osc = crate::agent::OscMetadata::new();
            loop {
                tokio::time::sleep(Duration::from_millis(300)).await;

                let (scrollback, prev_agent, prev_state) = {
                    let s = state.read().await;
                    let pane = s.pane(pane_id);
                    let sb = pane.map(|p| p.scrollback.clone());
                    let ag = pane.and_then(|p| p.agent);
                    let st = pane.map(|p| p.agent_state);
                    (sb, ag, st)
                };

                if let Some(data) = scrollback {
                    // Parse OSC sequences from raw output.
                    let text = String::from_utf8_lossy(&data);
                    osc.update_from_output(&text);

                    let (candidate, candidate_state) = detector.detect(&data, &osc);
                    if let Some(confirmed_agent) = tracker.observe(candidate) {
                        if prev_agent != Some(confirmed_agent) || prev_state != Some(candidate_state) {
                            let mut s = state.write().await;
                            if let Some(pane) = s.pane_mut(pane_id) {
                                pane.agent = Some(confirmed_agent);
                                pane.agent_state = candidate_state;
                                // Apply OSC metadata.
                                if let Some(ref title) = osc.title {
                                    pane.title = title.clone();
                                }
                                if let Some(progress) = osc.progress {
                                    pane.progress = Some(progress);
                                }
                            }
                            let _ = render_tx.send(true);
                            // Broadcast agent state change.
                            if let Some(ref tx) = broadcast_tx {
                                let agent_name = format!("{:?}", confirmed_agent).to_lowercase();
                                let state_name = format!("{:?}", candidate_state).to_lowercase();
                                let _ = tx.send(rpc::agent_state_event(
                                    pane_id, &agent_name, &state_name,
                                ));
                            }
                        }
                    }
                }

                {
                    let s = state.read().await;
                    if s.pane(pane_id).is_none() || s.quit_requested {
                        break;
                    }
                }
            }
        });
    }

    // ---- event handlers ---------------------------------------------------

    async fn handle_input_event(
        event: Event,
        state: &Arc<RwLock<AppState>>,
        render_tx: &tokio::sync::watch::Sender<bool>,
        merged_pty_tx: &mpsc::UnboundedSender<(PaneId, PtyEvent)>,
        broadcast_tx: &Option<tokio::sync::broadcast::Sender<String>>,
    ) {
        match event {
            Event::Key(key) => {
                if key.kind != KeyEventKind::Press {
                    return;
                }

                {
                    let s = state.read().await;
                    if s.palette_open {
                        let kc = key.code;
                        let km = key.modifiers;
                        drop(s);

                        match kc {
                            crossterm::event::KeyCode::Esc => {
                                let mut s = state.write().await;
                                s.palette_open = false;
                                s.palette_query.clear();
                                s.palette_selected = 0;
                            }
                            crossterm::event::KeyCode::Enter => {
                                let mut s = state.write().await;
                                let query = s.palette_query.clone();
                                let selected = s.palette_selected;
                                let registry =
                                    crate::ui::command_palette::ActionRegistry::with_defaults();
                                let results = crate::ui::command_palette::FuzzyMatcher::filter(
                                    &query,
                                    registry.all(),
                                    selected + 1,
                                );
                                if let Some(result) = results.get(selected) {
                                    let cmd = result.action.command.clone();
                                    s.palette_open = false;
                                    s.palette_query.clear();
                                    s.palette_selected = 0;
                                    drop(s);
                                    Self::execute_command(
                                        cmd,
                                        state,
                                        render_tx,
                                        merged_pty_tx,
                                        broadcast_tx,
                                    )
                                    .await;
                                } else {
                                    s.palette_open = false;
                                    s.palette_query.clear();
                                    s.palette_selected = 0;
                                }
                            }
                            crossterm::event::KeyCode::Up => {
                                let mut s = state.write().await;
                                s.palette_selected = s.palette_selected.saturating_sub(1);
                            }
                            crossterm::event::KeyCode::Down => {
                                let mut s = state.write().await;
                                let query = s.palette_query.clone();
                                let registry =
                                    crate::ui::command_palette::ActionRegistry::with_defaults();
                                let max = crate::ui::command_palette::FuzzyMatcher::filter(
                                    &query, registry.all(), 50,
                                ).len().saturating_sub(1);
                                s.palette_selected = (s.palette_selected + 1).min(max);
                            }
                            crossterm::event::KeyCode::Backspace => {
                                let mut s = state.write().await;
                                s.palette_query.pop();
                                s.palette_selected = 0;
                            }
                            crossterm::event::KeyCode::Char(c)
                                if km == KeyModifiers::NONE || km == KeyModifiers::SHIFT =>
                            {
                                let mut s = state.write().await;
                                s.palette_query.push(c);
                                s.palette_selected = 0;
                            }
                            _ => {}
                        }
                        return;
                    }
                }

                let (command, should_forward) = {
                    let mut s = state.write().await;
                    let result = s.dispatch_key(key);
                    match result {
                        DispatchResult::Command(cmd) => (Some(cmd), false),
                        DispatchResult::Consumed => (None, false),
                        DispatchResult::Ignored => (None, true),
                    }
                };

                if let Some(cmd) = command {
                    Self::execute_command(cmd, state, render_tx, merged_pty_tx, broadcast_tx).await;
                } else if should_forward {
                    let mut s = state.write().await;
                    if let Some(active_id) = s.active_pane()
                        && let Some(bytes) = key_to_bytes(&key)
                    {
                        let _ = s.sessions.forward_input(active_id, bytes);
                    }
                }
            }
            Event::Mouse(mouse) => {
                match mouse.kind {
                    MouseEventKind::Down(crossterm::event::MouseButton::Left) => {
                        let term_size =
                            crossterm::terminal::size().unwrap_or((80, 24));
                        let (cols, rows) = (term_size.0, term_size.1);
                        let mx = mouse.column;
                        let my = mouse.row;

                        // Sidebar click (x < 3 = workspace switcher).
                        {
                            let s = state.read().await;
                            if mx < 3 {
                                let idx = my.saturating_sub(1) as usize; // row 0 = header
                                if idx < s.workspaces.len() {
                                    drop(s);
                                    let mut s2 = state.write().await;
                                    s2.active_workspace = idx;
                                    return;
                                }
                                // Check "+" new tab button (below separator).
                                if my >= s.workspaces.len() as u16 + 2 && my < s.workspaces.len() as u16 + 4 {
                                    drop(s);
                                    // Trigger new tab via command handler.
                                    // We can't easily call execute_command here,
                                    // so spawn a task to do it.
                                    let st = state.clone();
                                    let rt = render_tx.clone();
                                    let mt = merged_pty_tx.clone();
                                    let bt = broadcast_tx.clone();
                                    tokio::spawn(async move {
                                        Self::execute_command(
                                            Command::NewTab,
                                            &st,
                                            &rt,
                                            &mt,
                                            &bt,
                                        ).await;
                                    });
                                    return;
                                }
                                return;
                            }
                        }

                        // Pane area click (x >= 3, y < rows - 1, ignoring status bar).
                        if mx >= 3 && my < rows.saturating_sub(1) {
                            let pane_area = ratatui::layout::Rect::new(
                                3, 0, cols.saturating_sub(3), rows.saturating_sub(1),
                            );
                            let s = state.read().await;
                            let rects =
                                s.pane_tree().compute_layout(pane_area);
                            for (pane_id, rect) in &rects {
                                if mx >= rect.x
                                    && mx < rect.x + rect.width
                                    && my >= rect.y
                                    && my < rect.y + rect.height
                                {
                                    drop(s);
                                    let mut s2 = state.write().await;
                                    s2.set_active_pane(*pane_id);
                                    return;
                                }
                            }
                        }
                    }
                    MouseEventKind::ScrollDown => {
                        let mx = mouse.column;
                        let my = mouse.row;
                        let term_size =
                            crossterm::terminal::size().unwrap_or((80, 24));
                        let (cols, rows) = (term_size.0, term_size.1);
                        if my >= 1 && my < rows.saturating_sub(1) {
                            let pane_area = ratatui::layout::Rect::new(
                                3, 0, cols.saturating_sub(3), rows.saturating_sub(1),
                            );
                            // First, check if near a pane border (±2px) for resize.
                            let s = state.read().await;
                            let rects = s.pane_tree().compute_layout(pane_area);

                            // Check if mouse is near any pane border for resize.
                            for (pane_id, rect) in &rects {
                                let near_left = mx >= rect.x.saturating_sub(2) && mx <= rect.x + 2 && mx > 0;
                                let near_right = mx >= (rect.x + rect.width).saturating_sub(2) && mx <= rect.x + rect.width + 2;
                                let near_top = my >= rect.y.saturating_sub(2) && my <= rect.y + 2 && my > 0;
                                let near_bottom = my >= (rect.y + rect.height).saturating_sub(2) && my <= rect.y + rect.height + 2;
                                if near_left || near_right || near_top || near_bottom {
                                    drop(s);
                                    let mut s2 = state.write().await;
                                    let delta = if near_left || near_top { 0.02 } else { -0.02 };
                                    s2.pane_tree_mut().resize(*pane_id, delta);
                                    let _ = render_tx.send(true);
                                    return;
                                }
                            }
                            // Otherwise, hit-test pane for scroll.
                            for (pane_id, rect) in &rects {
                                if mx >= rect.x
                                    && mx < rect.x + rect.width
                                    && my >= rect.y
                                    && my < rect.y + rect.height
                                {
                                    drop(s);
                                    let mut s2 = state.write().await;
                                    if let Some(pane) = s2.pane_mut(*pane_id)
                                    {
                                        pane.scroll_offset = pane.scroll_offset.saturating_add(1);
                                    }
                                    return;
                                }
                            }
                        }
                    }
                    MouseEventKind::ScrollUp => {
                        let mx = mouse.column;
                        let my = mouse.row;
                        let term_size =
                            crossterm::terminal::size().unwrap_or((80, 24));
                        let (cols, rows) = (term_size.0, term_size.1);
                        if my >= 1 && my < rows.saturating_sub(1) {
                            let pane_area = ratatui::layout::Rect::new(
                                0, 1, cols, rows.saturating_sub(2),
                            );
                            let s = state.read().await;
                            let rects =
                                s.pane_tree().compute_layout(pane_area);
                            for (pane_id, rect) in &rects {
                                if mx >= rect.x
                                    && mx < rect.x + rect.width
                                    && my >= rect.y
                                    && my < rect.y + rect.height
                                {
                                    drop(s);
                                    let mut s2 = state.write().await;
                                    if let Some(pane) =
                                        s2.pane_mut(*pane_id)
                                    {
                                        pane.scroll_offset =
                                            pane.scroll_offset
                                                .saturating_sub(1);
                                    }
                                    return;
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::Resize(cols, rows) => {
                let mut s = state.write().await;
                let ids: Vec<PaneId> = s.panes().iter().map(|p| p.id).collect();
                for id in ids {
                    let _ = s.sessions.resize(id, rows, cols);
                }
            }
            _ => {}
        }
    }

    async fn execute_command(
        cmd: Command,
        state: &Arc<RwLock<AppState>>,
        render_tx: &tokio::sync::watch::Sender<bool>,
        merged_pty_tx: &mpsc::UnboundedSender<(PaneId, PtyEvent)>,
        broadcast_tx: &Option<tokio::sync::broadcast::Sender<String>>,
    ) {
        match cmd {
            Command::NewSession => {
                let (shell, id) = {
                    let mut s = state.write().await;
                    let shell = s.config.shell.clone();
                    match s.sessions.spawn_inner(&shell) {
                        Ok(id) => (shell, Some(id)),
                        Err(e) => {
                            tracing::error!("failed to spawn session: {e}");
                            (shell, None)
                        }
                    }
                };
                if let Some(id) = id {
                    let mut s = state.write().await;
                    let pane = PaneState::new(id, shell);
                    s.add_pane(pane);
                    s.set_active_pane(id);
                    if let Some(rx) = s.sessions.take_event_rx(id) {
                        let tx = merged_pty_tx.clone();
                        tokio::spawn(Self::forward_pty_events(id, rx, tx));
                    }
                    Self::spawn_detection_task(state.clone(), id, render_tx.clone(), broadcast_tx.clone());
                }
            }
            Command::Quit => {
                let mut s = state.write().await;
                s.quit_requested = true;
                if let Some(tx) = broadcast_tx {
                    let _ = tx.send(rpc::server_shutdown_event("user requested quit"));
                }
            }
            Command::Detach => {
                tracing::info!("Detach command received");
            }
            Command::ClosePane => {
                let mut s = state.write().await;
                if let Some(active_id) = s.active_pane() {
                    if s.pane_count() <= 1 {
                        s.quit_requested = true;
                    } else {
                        let _ = s.sessions.kill(active_id);
                        s.remove_pane(active_id);
                    }
                }
            }
            Command::SplitHorizontal => {
                let mut s = state.write().await;
                if let Some(active_id) = s.active_pane() {
                    let shell = s.config.shell.clone();
                    match s.sessions.spawn_inner(&shell) {
                        Ok(new_id) => {
                            let pane = PaneState::new(new_id, shell);
                            s.pane_tree_mut().split_specific(
                                active_id,
                                crate::core::pane_tree::Direction::Horizontal,
                                new_id,
                            );
                            s.add_pane(pane);
                            s.set_active_pane(new_id);
                            if let Some(rx) = s.sessions.take_event_rx(new_id) {
                                let tx = merged_pty_tx.clone();
                                tokio::spawn(Self::forward_pty_events(new_id, rx, tx));
                            }
                            Self::spawn_detection_task(state.clone(), new_id, render_tx.clone(), broadcast_tx.clone());
                        }
                        Err(e) => {
                            tracing::error!("failed to spawn split pane: {e}");
                        }
                    }
                }
            }
            Command::SplitVertical => {
                let mut s = state.write().await;
                if let Some(active_id) = s.active_pane() {
                    let shell = s.config.shell.clone();
                    match s.sessions.spawn_inner(&shell) {
                        Ok(new_id) => {
                            let pane = PaneState::new(new_id, shell);
                            s.pane_tree_mut().split_specific(
                                active_id,
                                crate::core::pane_tree::Direction::Vertical,
                                new_id,
                            );
                            s.add_pane(pane);
                            s.set_active_pane(new_id);
                            if let Some(rx) = s.sessions.take_event_rx(new_id) {
                                let tx = merged_pty_tx.clone();
                                tokio::spawn(Self::forward_pty_events(new_id, rx, tx));
                            }
                            Self::spawn_detection_task(state.clone(), new_id, render_tx.clone(), broadcast_tx.clone());
                        }
                        Err(e) => {
                            tracing::error!("failed to spawn split pane: {e}");
                        }
                    }
                }
            }
            Command::NavigateLeft => {
                let mut s = state.write().await;
                if let Some(current) = s.active_pane()
                    && let Some(next) =
                        s.pane_tree().navigate(current, crate::core::pane_tree::Direction::Horizontal)
                {
                    s.set_active_pane(next);
                }
            }
            Command::NavigateRight => {
                let mut s = state.write().await;
                if let Some(current) = s.active_pane()
                    && let Some(next) = s.pane_tree().navigate_forward(current)
                {
                    s.set_active_pane(next);
                }
            }
            Command::NavigateUp => {
                let mut s = state.write().await;
                if let Some(current) = s.active_pane()
                    && let Some(next) =
                        s.pane_tree().navigate(current, crate::core::pane_tree::Direction::Vertical)
                {
                    s.set_active_pane(next);
                }
            }
            Command::NavigateDown => {
                let mut s = state.write().await;
                if let Some(current) = s.active_pane()
                    && let Some(next) = s.pane_tree().navigate_forward(current)
                {
                    s.set_active_pane(next);
                }
            }
            Command::ToggleSidebar => {
                let mut s = state.write().await;
                s.sidebar_visible = !s.sidebar_visible;
            }
            Command::OpenPalette => {
                let mut s = state.write().await;
                s.palette_open = true;
            }
            Command::ResizeIncrease => {
                let mut s = state.write().await;
                if let Some(active_id) = s.active_pane() {
                    s.pane_tree_mut().resize(active_id, 0.05);
                }
            }
            Command::ResizeDecrease => {
                let mut s = state.write().await;
                if let Some(active_id) = s.active_pane() {
                    s.pane_tree_mut().resize(active_id, -0.05);
                }
            }
            Command::NewTab => {
                let (shell, new_id) = {
                    let mut s = state.write().await;
                    let shell = s.config.shell.clone();
                    match s.sessions.spawn_inner(&shell) {
                        Ok(id) => (shell, Some(id)),
                        Err(e) => {
                            tracing::error!("failed to spawn tab session: {e}");
                            (shell, None)
                        }
                    }
                };
                if let Some(id) = new_id {
                    let mut s = state.write().await;
                    let tab_index = s.workspaces.len();
                    let mut ws = crate::core::workspace::Workspace::new(
                        tab_index,
                        format!("meper-{tab_index}"),
                        id,
                    );
                    let pane = PaneState::new(id, shell);
                    ws.add_pane(pane);
                    s.workspaces.push(ws);
                    s.active_workspace = s.workspaces.len() - 1;
                    if let Some(rx) = s.sessions.take_event_rx(id) {
                        let tx = merged_pty_tx.clone();
                        tokio::spawn(Self::forward_pty_events(id, rx, tx));
                    }
                    Self::spawn_detection_task(state.clone(), id, render_tx.clone(), broadcast_tx.clone());
                }
            }
            Command::NextTab => {
                let mut s = state.write().await;
                let count = s.workspace_count();
                if count > 1 {
                    s.active_workspace = (s.active_workspace + 1) % count;
                }
            }
            Command::PrevTab => {
                let mut s = state.write().await;
                let count = s.workspace_count();
                if count > 1 {
                    s.active_workspace = (s.active_workspace + count - 1) % count;
                }
            }
            Command::CloseTab => {
                let mut s = state.write().await;
                if s.workspace_count() <= 1 {
                    s.quit_requested = true;
                } else {
                    let ws_idx = s.active_workspace;
                    // Kill all PTY sessions in the workspace being closed.
                    let pane_ids: Vec<PaneId> =
                        s.workspaces[ws_idx].panes.iter().map(|p| p.id).collect();
                    for pid in pane_ids {
                        let _ = s.sessions.kill(pid);
                    }
                    s.workspaces.remove(ws_idx);
                    // Adjust active_workspace index.
                    if s.active_workspace >= s.workspaces.len() {
                        s.active_workspace = s.workspaces.len().saturating_sub(1);
                    }
                }
            }
            Command::RenameTab(ref name) => {
                let mut s = state.write().await;
                s.active_workspace_mut().name = name.clone();
            }
        }
    }

    async fn handle_pty_event(
        pane_id: PaneId,
        event: PtyEvent,
        state: &Arc<RwLock<AppState>>,
        _merged_pty_tx: &mpsc::UnboundedSender<(PaneId, PtyEvent)>,
        broadcast_tx: &Option<tokio::sync::broadcast::Sender<String>>,
    ) {
        match event {
            PtyEvent::Started(sid) => {
                let mut s = state.write().await;
                tracing::info!("session {sid} started (pane {pane_id:?})");
                if s.active_pane().is_none() {
                    s.set_active_pane(PaneId(sid));
                }
            }
            PtyEvent::Output(data) => {
                // Broadcast pane.output event to clients.
                if let Some(tx) = broadcast_tx {
                    let _ = tx.send(rpc::pane_output_event(pane_id, &data));
                }

                let mut s = state.write().await;
                s.append_output(pane_id, &data);
                if let Some(screen_text) = s.sessions.process_pty_output(pane_id, &data)
                    && let Some(pane) = s.pane_mut(pane_id)
                {
                    pane.terminal_screen = screen_text;
                }
            }
            PtyEvent::Error(msg) => {
                let mut s = state.write().await;
                let err_bytes = format!("\r\n[PTY ERROR] {msg}\r\n").into_bytes();
                s.append_output(pane_id, &err_bytes);
                if let Some(pane) = s.pane_mut(pane_id) {
                    pane.terminal_screen.push_str(&format!("\r\n[PTY ERROR] {msg}\r\n"));
                }
            }
            PtyEvent::Exited(sid) => {
                if let Some(tx) = broadcast_tx {
                    let _ = tx.send(rpc::pane_died_event(pane_id));
                }

                let mut s = state.write().await;
                tracing::info!("session {sid} exited (pane {pane_id:?})");
                let exit_msg = format!("\r\n[Session {sid} exited]\r\n").into_bytes();
                s.append_output(pane_id, &exit_msg);
                if let Some(pane) = s.pane_mut(pane_id) {
                    pane.terminal_screen.push_str(&format!("\r\n[Session {sid} exited]\r\n"));
                }

                if s.active_pane() == Some(pane_id) {
                    let _ = s.sessions.kill(pane_id);
                    s.remove_pane(pane_id);
                    if s.pane_count() == 0 {
                        s.quit_requested = true;
                    }
                } else {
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
    use crossterm::event::KeyModifiers;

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
