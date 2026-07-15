use crate::core::event::SessionId;
use crate::pty::error::PtyError;
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use std::io::Read;
use std::io::Write as IoWrite;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

static NEXT_SESSION_ID: AtomicUsize = AtomicUsize::new(0);

/// Handle to a running PTY session — command sender (for writes/resize/kill)
/// and event receiver (for output/errors/exit notifications).
pub struct PtyHandle {
    pub id: SessionId,
    pub cmd_tx: UnboundedSender<PtyCommand>,
    event_rx: Option<UnboundedReceiver<PtyEvent>>,
}

impl PtyHandle {
    /// Take ownership of the event receiver. Returns `None` if already taken.
    pub fn take_event_rx(&mut self) -> Option<UnboundedReceiver<PtyEvent>> {
        self.event_rx.take()
    }
}

/// Commands sent TO a PTY session.
#[derive(Debug)]
pub enum PtyCommand {
    /// Forward bytes to the PTY master (stdin of the child process).
    Write(Vec<u8>),
    /// Resize the PTY dimensions.
    Resize { rows: u16, cols: u16 },
    /// Kill the session (close writer, trigger cleanup).
    Kill,
}

/// Events emitted BY a PTY session.
#[derive(Debug, Clone)]
pub enum PtyEvent {
    /// The session was successfully spawned.
    Started(SessionId),
    /// Raw bytes received from the child process stdout.
    Output(Vec<u8>),
    /// A non-fatal error occurred (e.g. I/O failure).
    Error(String),
    /// The child process exited.
    Exited(SessionId),
}

/// Factory for spawning PTY sessions.
pub struct PtySession;

impl PtySession {
    /// Spawn a new ConPTY session running `shell`.
    ///
    /// Returns a [`PtyHandle`] that can be used to send commands and
    /// receive output events. Two tokio tasks are spawned internally:
    /// one blocking reader and one async writer.
    pub fn spawn(shell: &str) -> Result<PtyHandle, PtyError> {
        let pty_sys = native_pty_system();
        let pty_pair = pty_sys
            .openpty(PtySize {
                rows: 24,
                cols: 80,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| PtyError::Spawn(e.to_string()))?;

        let master = pty_pair.master;
        let slave = pty_pair.slave;

        let reader = master
            .try_clone_reader()
            .map_err(|e| PtyError::Spawn(e.to_string()))?;

        let mut writer = master
            .take_writer()
            .map_err(|e| PtyError::Spawn(e.to_string()))?;

        // Spawn the child process via the slave. Its stdio is connected
        // to the ConPTY pseudo console through the master/slave pair.
        // Split the shell string into program + args for CommandBuilder.
        // e.g. "cmd.exe /c echo hello" → program="cmd.exe", args=["/c","echo","hello"]
        let mut parts = shell.split_whitespace();
        let program = parts.next().unwrap_or(shell);
        let mut cmd = CommandBuilder::new(program);
        for arg in parts {
            cmd.arg(arg);
        }
        let mut child = slave
            .spawn_command(cmd)
            .map_err(|e| PtyError::Spawn(e.to_string()))?;

        let id = NEXT_SESSION_ID.fetch_add(1, Ordering::SeqCst);

        let (cmd_tx, mut cmd_rx) = unbounded_channel::<PtyCommand>();
        let (event_tx, event_rx) = unbounded_channel::<PtyEvent>();

        // ---- reader task (blocking I/O) -----------------------------------
        let mut reader: Box<dyn Read + Send> = reader;
        let event_tx_reader = event_tx.clone();
        tokio::task::spawn_blocking(move || {
            let mut buf = [0u8; 4096];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if event_tx_reader
                            .send(PtyEvent::Output(buf[..n].to_vec()))
                            .is_err()
                        {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = event_tx_reader.send(PtyEvent::Error(e.to_string()));
                        break;
                    }
                }
            }
            let _ = event_tx_reader.send(PtyEvent::Exited(id));
        });

        // ---- writer task (async) — holds master for resizes --------------
        tokio::spawn(async move {
            while let Some(cmd) = cmd_rx.recv().await {
                match cmd {
                    PtyCommand::Write(data) => {
                        let _ = writer.write_all(&data);
                    }
                    PtyCommand::Resize { rows, cols } => {
                        let _ = master.resize(PtySize {
                            rows,
                            cols,
                            pixel_width: 0,
                            pixel_height: 0,
                        });
                    }
                    PtyCommand::Kill => break,
                }
            }
        });

        // ---- child reaper (blocking — wait for process exit) --------------
        tokio::task::spawn_blocking(move || {
            let _ = child.wait();
        });

        // Notify that the session is ready.
        let _ = event_tx.send(PtyEvent::Started(id));

        Ok(PtyHandle {
            id,
            cmd_tx,
            event_rx: Some(event_rx),
        })
    }
}
