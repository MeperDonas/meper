//! Client-side state projection — render-only subset of AppState.
//! (Phase 3 foundation — full implementation in Phase 2.)
//
// ClientState is a Clone-able snapshot of server state:
// pane layout rects, scrollback, agent status, UI flags.
// Contains no PTY handles or tokio task join handles.
