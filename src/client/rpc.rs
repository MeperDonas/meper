//! RPC client — framed newline reader/writer for JSON-RPC over local socket.
//!
//! Sends requests and parses responses/events. Uses `duplex()`-compatible
//! framing for testability (any `AsyncRead` + `AsyncWrite`).

use anyhow::Context;
use serde::Deserialize;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::client::state::RpcEvent;

/// A client for sending JSON-RPC requests and receiving responses/events
/// over a framed (newline-delimited) connection.
pub struct RpcClient<R: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin> {
    reader: BufReader<R>,
}

impl<R: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin> RpcClient<R> {
    /// Wrap an async I/O stream into an RPC client.
    pub fn new(stream: R) -> Self {
        Self {
            reader: BufReader::new(stream),
        }
    }

    /// Send a JSON-RPC request and await the response.
    ///
    /// Returns the `result` field on success, or an error string on failure.
    pub async fn send_request(
        &mut self,
        method: &str,
        params: Value,
        id: u64,
    ) -> anyhow::Result<Value> {
        let request = serde_json::json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
            "id": id,
        });
        let mut line = serde_json::to_string(&request)?;
        line.push('\n');

        self.reader.get_mut().write_all(line.as_bytes()).await?;

        // Read the response line.
        let mut response_line = String::new();
        self.reader.read_line(&mut response_line).await?;

        let response: RpcResponse =
            serde_json::from_str(response_line.trim()).context("invalid JSON-RPC response")?;

        if let Some(err) = response.error {
            anyhow::bail!("RPC error {}: {}", err.code, err.message);
        }

        Ok(response.result.unwrap_or(Value::Null))
    }

    /// Read the next event notification from the stream.
    ///
    /// Blocks until a complete line is received. Returns `None` on EOF.
    pub async fn read_event(&mut self) -> anyhow::Result<Option<RpcEvent>> {
        let mut line = String::new();
        let n = self.reader.read_line(&mut line).await?;
        if n == 0 {
            return Ok(None);
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }

        let event: RpcEvent = serde_json::from_str(trimmed)
            .with_context(|| format!("invalid event: {}", trimmed))?;

        Ok(Some(event))
    }
}

/// Internal: JSON-RPC response envelope.
#[derive(Debug, Deserialize)]
struct RpcResponse {
    #[allow(dead_code)]
    jsonrpc: String,
    #[serde(default)]
    result: Option<Value>,
    #[serde(default)]
    error: Option<RpcErrorData>,
}

#[derive(Debug, Deserialize)]
struct RpcErrorData {
    code: i32,
    message: String,
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::duplex;

    #[tokio::test]
    async fn send_request_and_read_response() {
        let (client_stream, server_stream) = duplex(1024);
        let mut client = RpcClient::new(client_stream);

        // Spawn a fake server that writes a response.
        tokio::spawn(async move {
            let mut reader = BufReader::new(server_stream);
            let mut line = String::new();
            reader.read_line(&mut line).await.unwrap();
            // Verify it's a valid request.
            let _req: Value = serde_json::from_str(line.trim()).unwrap();

            // Write response.
            let mut writer = reader.into_inner();
            writer
                .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"pane_id\":42}}\n")
                .await
                .unwrap();
        });

        let result = client
            .send_request("pane.spawn", serde_json::json!({}), 1)
            .await
            .unwrap();

        assert_eq!(result["pane_id"], 42);
    }

    #[tokio::test]
    async fn read_event_from_stream() {
        let (client_stream, mut server_stream) = duplex(1024);
        let mut client = RpcClient::new(client_stream);

        // Write an event from the server side.
        let event_json = r#"{"jsonrpc":"2.0","method":"pane.output","params":{"pane_id":1,"data":"hello"}}"#;
        server_stream
            .write_all(format!("{}\n", event_json).as_bytes())
            .await
            .unwrap();

        let event = client.read_event().await.unwrap().unwrap();
        match event {
            RpcEvent::PaneOutput { pane_id, data } => {
                assert_eq!(pane_id, 1);
                assert_eq!(data, "hello");
            }
            _ => panic!("expected PaneOutput"),
        }
    }

    #[tokio::test]
    async fn send_request_error_response() {
        let (client_stream, server_stream) = duplex(1024);
        let mut client = RpcClient::new(client_stream);

        tokio::spawn(async move {
            let mut reader = BufReader::new(server_stream);
            let mut line = String::new();
            reader.read_line(&mut line).await.unwrap();

            let mut writer = reader.into_inner();
            writer
                .write_all(
                    b"{\"jsonrpc\":\"2.0\",\"id\":2,\"error\":{\"code\":-32601,\"message\":\"not found\"}}\n",
                )
                .await
                .unwrap();
        });

        let result = client
            .send_request("bad.method", serde_json::json!({}), 2)
            .await;
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("not found"));
    }
}
