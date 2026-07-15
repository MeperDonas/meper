//! JSON-RPC 2.0 method dispatch and response formatting.
//!
//! # Protocol
//!
//! All messages are single-line JSON terminated by `\n`. Requests include an
//! `id` field; responses echo it. Events (server → client) omit `id` per
//! the JSON-RPC 2.0 notification spec.
//!
//! # Methods
//!
//! | Method        | Params                          | Result          |
//! |---------------|---------------------------------|-----------------|
//! | `pane.spawn`  | `{shell?: string}`              | `{pane_id: N}`  |
//! | `pane.kill`   | `{pane_id: N}`                  | `{}`            |
//! | `pane.input`  | `{pane_id: N, data: string}`    | `{}`            |
//! | `pane.resize` | `{pane_id: N, rows: u16, cols: u16}` | `{}`      |
//! | `pane.list`   | `{}`                            | `{panes: [...]}`|
//! | `server.quit` | `{}`                            | `{}`            |
//! | `session.info`| `{}`                            | `{panes: N, name: string}` |

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio::sync::RwLock;

use crate::core::pane_state::{PaneId, PaneState};
use crate::core::state::AppState;
use crate::pty::session::PtyEvent;

/// JSON-RPC 2.0 request received from a client.
#[derive(Debug, Deserialize)]
pub struct RpcRequest {
    pub jsonrpc: String,
    pub method: String,
    #[serde(default)]
    pub params: Value,
    pub id: Value,
}

/// A successful JSON-RPC response.
#[derive(Debug, Serialize)]
pub struct RpcResponse {
    pub jsonrpc: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

/// JSON-RPC error object.
#[derive(Debug, Serialize)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
}

/// Standard JSON-RPC 2.0 error codes.
#[allow(dead_code)]
pub mod error_codes {
    pub const PARSE_ERROR: i32 = -32700;
    pub const INVALID_REQUEST: i32 = -32600;
    pub const METHOD_NOT_FOUND: i32 = -32601;
    pub const INVALID_PARAMS: i32 = -32602;
    pub const INTERNAL_ERROR: i32 = -32603;
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Handle a single JSON-RPC request received from a client.
///
/// Returns `Option<String>` — `None` for notifications (no response expected),
/// `Some(json_string)` for requests that need a reply.
pub async fn handle_request(
    line: &str,
    state: &Arc<RwLock<AppState>>,
    merged_pty_tx: &mpsc::UnboundedSender<(PaneId, PtyEvent)>,
) -> Option<String> {
    // Parse the request.
    let request: RpcRequest = match serde_json::from_str(line) {
        Ok(req) => req,
        Err(e) => {
            return Some(error_response(None, error_codes::PARSE_ERROR, &e.to_string()));
        }
    };

    // Dispatch to the appropriate handler.
    let result = match request.method.as_str() {
        "pane.spawn" => handle_pane_spawn(&request.params, state, merged_pty_tx).await,
        "pane.kill" => handle_pane_kill(&request.params, state).await,
        "pane.input" => handle_pane_input(&request.params, state).await,
        "pane.resize" => handle_pane_resize(&request.params, state).await,
        "pane.list" => handle_pane_list(state).await,
        "server.quit" => handle_server_quit(state).await,
        "session.info" => handle_session_info(state).await,
        _ => Err((error_codes::METHOD_NOT_FOUND, format!("method not found: {}", request.method))),
    };

    // Format response.
    match result {
        Ok(value) => Some(success_response(Some(&request.id), value)),
        Err((code, msg)) => Some(error_response(Some(&request.id), code, &msg)),
    }
}

/// Format a JSON-RPC event notification (server → client, no `id`).
pub fn format_event(method: &str, params: Value) -> String {
    let event = json!({
        "jsonrpc": "2.0",
        "method": method,
        "params": params,
    });
    format!("{}\n", serde_json::to_string(&event).unwrap_or_default())
}

/// Build a `pane.output` event.
pub fn pane_output_event(pane_id: PaneId, data: &[u8]) -> String {
    let text = String::from_utf8_lossy(data);
    format_event(
        "pane.output",
        json!({
            "pane_id": pane_id.0,
            "data": text,
        }),
    )
}

/// Build an `agent.state_changed` event.
pub fn agent_state_event(pane_id: PaneId, agent: &str, agent_state: &str) -> String {
    format_event(
        "agent.state_changed",
        json!({
            "pane_id": pane_id.0,
            "agent": agent,
            "agent_state": agent_state,
        }),
    )
}

/// Build a `pane.died` event.
pub fn pane_died_event(pane_id: PaneId) -> String {
    format_event(
        "pane.died",
        json!({
            "pane_id": pane_id.0,
        }),
    )
}

/// Build a `server.shutdown` event.
pub fn server_shutdown_event(reason: &str) -> String {
    format_event(
        "server.shutdown",
        json!({
            "reason": reason,
        }),
    )
}

// ---------------------------------------------------------------------------
// Method handlers (async — access state via RwLock)
// ---------------------------------------------------------------------------

/// Handle `pane.spawn`.
async fn handle_pane_spawn(
    params: &Value,
    state: &Arc<RwLock<AppState>>,
    merged_pty_tx: &mpsc::UnboundedSender<(PaneId, PtyEvent)>,
) -> Result<Value, (i32, String)> {
    let shell = params
        .get("shell")
        .and_then(|v| v.as_str())
        .unwrap_or("cmd.exe")
        .to_string();

    let new_id = {
        let mut s = state.write().await;
        s.sessions
            .spawn_inner(&shell)
            .map_err(|e| (error_codes::INTERNAL_ERROR, format!("spawn failed: {e}")))?
    };

    {
        let mut s = state.write().await;
        let pane = PaneState::new(new_id, shell);
        s.add_pane(pane);
        s.set_active_pane(new_id);

        // Forward PTY events.
        if let Some(rx) = s.sessions.take_event_rx(new_id) {
            let tx = merged_pty_tx.clone();
            tokio::spawn(forward_pty_events(new_id, rx, tx));
        }
    }

    // Spawn agent detection.
    crate::server::event_loop::EventLoop::spawn_detection_task(
        state.clone(),
        new_id,
        tokio::sync::watch::channel(false).0, // dummy render_tx for headless
    );

    Ok(json!({ "pane_id": new_id.0 }))
}

/// Handle `pane.kill`.
async fn handle_pane_kill(
    params: &Value,
    state: &Arc<RwLock<AppState>>,
) -> Result<Value, (i32, String)> {
    let pane_id: usize = params
        .get("pane_id")
        .and_then(|v| v.as_u64())
        .map(|n| n as usize)
        .ok_or((error_codes::INVALID_PARAMS, "missing pane_id".into()))?;

    let mut s = state.write().await;
    let pid = PaneId(pane_id);
    let _ = s.sessions.kill(pid);
    s.remove_pane(pid);

    Ok(json!({}))
}

/// Handle `pane.input`.
async fn handle_pane_input(
    params: &Value,
    state: &Arc<RwLock<AppState>>,
) -> Result<Value, (i32, String)> {
    let pane_id: usize = params
        .get("pane_id")
        .and_then(|v| v.as_u64())
        .map(|n| n as usize)
        .ok_or((error_codes::INVALID_PARAMS, "missing pane_id".into()))?;

    let data: String = params
        .get("data")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or((error_codes::INVALID_PARAMS, "missing data".into()))?;

    let mut s = state.write().await;
    s.sessions
        .forward_input(PaneId(pane_id), data.into_bytes())
        .map_err(|e| (error_codes::INTERNAL_ERROR, format!("input failed: {e}")))?;

    Ok(json!({}))
}

/// Handle `pane.resize`.
async fn handle_pane_resize(
    params: &Value,
    state: &Arc<RwLock<AppState>>,
) -> Result<Value, (i32, String)> {
    let pane_id: usize = params
        .get("pane_id")
        .and_then(|v| v.as_u64())
        .map(|n| n as usize)
        .ok_or((error_codes::INVALID_PARAMS, "missing pane_id".into()))?;

    let rows: u16 = params
        .get("rows")
        .and_then(|v| v.as_u64())
        .map(|n| n as u16)
        .ok_or((error_codes::INVALID_PARAMS, "missing rows".into()))?;

    let cols: u16 = params
        .get("cols")
        .and_then(|v| v.as_u64())
        .map(|n| n as u16)
        .ok_or((error_codes::INVALID_PARAMS, "missing cols".into()))?;

    let mut s = state.write().await;
    s.sessions
        .resize(PaneId(pane_id), rows, cols)
        .map_err(|e| (error_codes::INTERNAL_ERROR, format!("resize failed: {e}")))?;

    Ok(json!({}))
}

/// Handle `pane.list`.
async fn handle_pane_list(
    state: &Arc<RwLock<AppState>>,
) -> Result<Value, (i32, String)> {
    let s = state.read().await;
    let panes: Vec<Value> = s
        .panes
        .iter()
        .map(|p| {
            json!({
                "pane_id": p.id.0,
                "title": p.title,
                "agent": p.agent.map(|a| format!("{:?}", a)),
                "agent_state": format!("{:?}", p.agent_state),
            })
        })
        .collect();

    Ok(json!({ "panes": panes }))
}

/// Handle `server.quit`.
async fn handle_server_quit(
    state: &Arc<RwLock<AppState>>,
) -> Result<Value, (i32, String)> {
    let mut s = state.write().await;
    s.quit_requested = true;
    Ok(json!({}))
}

/// Handle `session.info`.
async fn handle_session_info(
    state: &Arc<RwLock<AppState>>,
) -> Result<Value, (i32, String)> {
    let s = state.read().await;
    Ok(json!({
        "panes": s.panes.len(),
        "shell": s.config.shell,
        "quit_requested": s.quit_requested,
    }))
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Forward PTY events from a pane's receiver to the merged channel.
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

fn success_response(id: Option<&Value>, result: Value) -> String {
    let resp = RpcResponse {
        jsonrpc: "2.0".into(),
        id: id.cloned(),
        result: Some(result),
        error: None,
    };
    serde_json::to_string(&resp).unwrap_or_else(|_| r#"{"jsonrpc":"2.0","error":{"code":-32603,"message":"serialization error"}}"#.into())
}

fn error_response(id: Option<&Value>, code: i32, message: &str) -> String {
    let resp = RpcResponse {
        jsonrpc: "2.0".into(),
        id: id.cloned(),
        result: None,
        error: Some(RpcError {
            code,
            message: message.to_string(),
        }),
    };
    serde_json::to_string(&resp).unwrap_or_else(|_| r#"{"jsonrpc":"2.0","error":{"code":-32603,"message":"serialization error"}}"#.into())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_response_format() {
        let resp = error_response(Some(&json!(1)), error_codes::METHOD_NOT_FOUND, "not found");
        let parsed: Value = serde_json::from_str(&resp).unwrap();
        assert_eq!(parsed["jsonrpc"], "2.0");
        assert_eq!(parsed["id"], 1);
        assert_eq!(parsed["error"]["code"], error_codes::METHOD_NOT_FOUND);
        assert_eq!(parsed["error"]["message"], "not found");
    }

    #[test]
    fn success_response_format() {
        let resp = success_response(Some(&json!(2)), json!({"ok": true}));
        let parsed: Value = serde_json::from_str(&resp).unwrap();
        assert_eq!(parsed["jsonrpc"], "2.0");
        assert_eq!(parsed["id"], 2);
        assert_eq!(parsed["result"]["ok"], true);
    }

    #[test]
    fn event_format_has_no_id() {
        let event = format_event("pane.output", json!({"pane_id": 1, "data": "hello"}));
        let parsed: Value = serde_json::from_str(event.trim()).unwrap();
        assert_eq!(parsed["jsonrpc"], "2.0");
        assert_eq!(parsed["method"], "pane.output");
        assert!(parsed.get("id").is_none());
    }

    #[test]
    fn pane_output_event_structure() {
        let event = pane_output_event(PaneId(3), b"test output");
        let parsed: Value = serde_json::from_str(event.trim()).unwrap();
        assert_eq!(parsed["params"]["pane_id"], 3);
        assert_eq!(parsed["params"]["data"], "test output");
    }

    #[test]
    fn pane_died_event_structure() {
        let event = pane_died_event(PaneId(7));
        let parsed: Value = serde_json::from_str(event.trim()).unwrap();
        assert_eq!(parsed["method"], "pane.died");
        assert_eq!(parsed["params"]["pane_id"], 7);
    }

    #[test]
    fn agent_state_event_structure() {
        let event = agent_state_event(PaneId(1), "Shell", "Idle");
        let parsed: Value = serde_json::from_str(event.trim()).unwrap();
        assert_eq!(parsed["method"], "agent.state_changed");
        assert_eq!(parsed["params"]["agent"], "Shell");
        assert_eq!(parsed["params"]["agent_state"], "Idle");
    }

    #[test]
    fn request_deserialization() {
        let req: RpcRequest = serde_json::from_str(
            r#"{"jsonrpc":"2.0","method":"pane.spawn","params":{},"id":1}"#,
        )
        .unwrap();
        assert_eq!(req.method, "pane.spawn");
        assert_eq!(req.id, json!(1));
    }
}
