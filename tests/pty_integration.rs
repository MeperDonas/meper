/// Integration test: spawn a real ConPTY with `cmd.exe /c echo hello`
/// and verify that PtyEvent::Output contains the expected text.
#[cfg(windows)]
#[tokio::test]
async fn spawn_cmd_echo_hello() {
    use meper::pty::session::{PtyCommand, PtyEvent, PtySession};
    use tokio::time::{timeout, Duration};

    let mut handle = PtySession::spawn("cmd.exe /c echo hello")
        .expect("failed to spawn PTY session");
    let mut event_rx = handle
        .take_event_rx()
        .expect("missing event receiver");

    let mut output_received = false;
    let mut exited = false;

    // Wait up to 10 seconds for output events.
    let result = timeout(Duration::from_secs(10), async {
        while let Some(event) = event_rx.recv().await {
            match event {
                PtyEvent::Started(_) => {}
                PtyEvent::Output(data) => {
                    let text = String::from_utf8_lossy(&data);
                    if text.contains("hello") {
                        output_received = true;
                        // Send kill to close the session cleanly.
                        let _ = handle.cmd_tx.send(PtyCommand::Kill);
                    }
                }
                PtyEvent::Error(msg) => {
                    eprintln!("[test PTY error] {msg}");
                }
                PtyEvent::Exited(_) => {
                    exited = true;
                    break;
                }
            }
        }
        (output_received, exited)
    })
    .await;

    match result {
        Ok((got_output, _got_exit)) => {
            assert!(
                got_output,
                "expected PTY output containing 'hello' (exited event received: {_got_exit})"
            );
        }
        Err(_) => {
            if output_received {
                // Output was received — the test passes. Exited may not fire
                // on some ConPTY configurations; that's a known limitation.
                return;
            }
            panic!("timed out waiting for PTY output");
        }
    }
}
