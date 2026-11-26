//! JSON-RPC 2.0 over `Content-Length` framed streams (LSP base protocol).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use futures::channel::oneshot;
use parking_lot::Mutex;
use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq)]
pub enum RpcError {
    /// The server answered with a JSON-RPC error.
    Server {
        code: i64,
        message: String,
    },
    /// The connection closed before an answer arrived.
    Disconnected,
    /// The request was cancelled by the client.
    Cancelled,
    Io(String),
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RpcError::Server { code, message } => write!(f, "server error {code}: {message}"),
            RpcError::Disconnected => write!(f, "language server connection closed"),
            RpcError::Cancelled => write!(f, "request cancelled"),
            RpcError::Io(e) => write!(f, "I/O error: {e}"),
        }
    }
}

impl std::error::Error for RpcError {}

/// Messages the server sends without being asked.
#[derive(Debug)]
pub enum Incoming {
    Notification {
        method: String,
        params: Value,
    },
    Request {
        id: Value,
        method: String,
        params: Value,
    },
    /// The stream ended (server exited or crashed).
    Closed,
}

#[derive(Default)]
struct PendingState {
    waiters: HashMap<i64, oneshot::Sender<Result<Value, RpcError>>>,
    /// Set when the stream ended; later requests fail at once instead of waiting forever.
    closed: bool,
}

type Pending = Arc<Mutex<PendingState>>;

pub struct Connection {
    /// Serialized messages for the writer thread; sending never blocks the caller.
    outgoing: std::sync::mpsc::Sender<Vec<u8>>,
    next_id: AtomicI64,
    pending: Pending,
}

/// Reads one framed message. Returns `Ok(None)` at end of stream.
pub fn read_message(reader: &mut impl BufRead) -> std::io::Result<Option<Value>> {
    let mut length: Option<usize> = None;
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            if length.is_some() {
                break;
            }
            continue;
        }
        if let Some((name, value)) = trimmed.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().ok();
        }
    }
    let len = length.ok_or_else(|| std::io::Error::other("missing Content-Length"))?;
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|e| std::io::Error::other(format!("invalid JSON body: {e}")))
}

pub fn write_message(writer: &mut dyn Write, value: &Value) -> std::io::Result<()> {
    let body = serde_json::to_vec(value)?;
    write!(writer, "Content-Length: {}\r\n\r\n", body.len())?;
    writer.write_all(&body)?;
    writer.flush()
}

impl Connection {
    /// Starts a reader thread. Unsolicited messages go to `incoming`.
    pub fn start(
        reader: impl Read + Send + 'static,
        writer: impl Write + Send + 'static,
        incoming: smol::channel::Sender<Incoming>,
    ) -> Arc<Self> {
        let pending: Pending = Arc::default();
        let (outgoing, queue) = std::sync::mpsc::channel::<Vec<u8>>();
        let conn = Arc::new(Self {
            outgoing,
            next_id: AtomicI64::new(1),
            pending: pending.clone(),
        });
        let mut writer = writer;
        std::thread::Builder::new()
            .name("lsp-writer".into())
            .spawn(move || {
                // Ends when the connection is dropped or the server stops reading.
                while let Ok(frame) = queue.recv() {
                    if writer
                        .write_all(&frame)
                        .and_then(|_| writer.flush())
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .expect("spawn lsp writer");
        std::thread::Builder::new()
            .name("lsp-reader".into())
            .spawn(move || {
                let mut reader = BufReader::new(reader);
                loop {
                    match read_message(&mut reader) {
                        Ok(Some(msg)) => dispatch(msg, &pending, &incoming),
                        Ok(None) => break,
                        Err(e) => {
                            log::warn!("language server stream error: {e}");
                            break;
                        }
                    }
                }
                let mut state = pending.lock();
                state.closed = true;
                for (_, tx) in state.waiters.drain() {
                    let _ = tx.send(Err(RpcError::Disconnected));
                }
                drop(state);
                let _ = incoming.send_blocking(Incoming::Closed);
            })
            .expect("spawn lsp reader");
        conn
    }

    fn send(&self, value: &Value) -> Result<(), RpcError> {
        let mut frame = Vec::new();
        write_message(&mut frame, value).map_err(|e| RpcError::Io(e.to_string()))?;
        self.outgoing
            .send(frame)
            .map_err(|_| RpcError::Io("the language server connection is closed".into()))
    }

    /// Sends a request; the returned id can be used to cancel it.
    pub fn request(
        &self,
        method: &str,
        params: Value,
    ) -> (i64, oneshot::Receiver<Result<Value, RpcError>>) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        {
            let mut state = self.pending.lock();
            if state.closed {
                let _ = tx.send(Err(RpcError::Disconnected));
                return (id, rx);
            }
            state.waiters.insert(id, tx);
        }
        let msg = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        if let Err(e) = self.send(&msg)
            && let Some(tx) = self.pending.lock().waiters.remove(&id)
        {
            let _ = tx.send(Err(e));
        }
        (id, rx)
    }

    pub fn notify(&self, method: &str, params: Value) -> Result<(), RpcError> {
        self.send(&json!({"jsonrpc": "2.0", "method": method, "params": params}))
    }

    pub fn respond(&self, id: Value, result: Result<Value, (i64, String)>) -> Result<(), RpcError> {
        let msg = match result {
            Ok(v) => json!({"jsonrpc": "2.0", "id": id, "result": v}),
            Err((code, message)) => {
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
            }
        };
        self.send(&msg)
    }

    /// Sends `$/cancelRequest` and resolves the waiter locally; a late reply is then ignored.
    pub fn cancel(&self, id: i64) {
        if let Some(tx) = self.pending.lock().waiters.remove(&id) {
            let _ = tx.send(Err(RpcError::Cancelled));
            let _ = self.notify("$/cancelRequest", json!({"id": id}));
        }
    }

    #[cfg(test)]
    pub fn pending_count(&self) -> usize {
        self.pending.lock().waiters.len()
    }
}

fn dispatch(msg: Value, pending: &Pending, incoming: &smol::channel::Sender<Incoming>) {
    let id = msg.get("id").cloned();
    let method = msg
        .get("method")
        .and_then(|m| m.as_str())
        .map(str::to_string);
    match (id, method) {
        (Some(id), None) => {
            let Some(n) = id.as_i64() else { return };
            let Some(tx) = pending.lock().waiters.remove(&n) else {
                // Late reply for a cancelled or unknown request.
                return;
            };
            let result = if let Some(err) = msg.get("error") {
                Err(RpcError::Server {
                    code: err.get("code").and_then(|c| c.as_i64()).unwrap_or(0),
                    message: err
                        .get("message")
                        .and_then(|m| m.as_str())
                        .unwrap_or_default()
                        .to_string(),
                })
            } else {
                Ok(msg.get("result").cloned().unwrap_or(Value::Null))
            };
            let _ = tx.send(result);
        }
        (Some(id), Some(method)) => {
            let params = msg.get("params").cloned().unwrap_or(Value::Null);
            let _ = incoming.send_blocking(Incoming::Request { id, method, params });
        }
        (None, Some(method)) => {
            let params = msg.get("params").cloned().unwrap_or(Value::Null);
            let _ = incoming.send_blocking(Incoming::Notification { method, params });
        }
        (None, None) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake server on the other end of two pipes.
    fn fake_server(
        script: impl FnOnce(&mut BufReader<std::io::PipeReader>, &mut std::io::PipeWriter)
        + Send
        + 'static,
    ) -> (Arc<Connection>, smol::channel::Receiver<Incoming>) {
        let (client_read, server_write) = std::io::pipe().unwrap();
        let (server_read, client_write) = std::io::pipe().unwrap();
        let (tx, rx) = smol::channel::unbounded();
        let conn = Connection::start(client_read, client_write, tx);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(server_read);
            let mut writer = server_write;
            script(&mut reader, &mut writer);
        });
        (conn, rx)
    }

    #[test]
    fn framing_round_trip_handles_multibyte_bodies_and_extra_headers() {
        let mut buf = Vec::new();
        write_message(&mut buf, &json!({"text": "héllo 🚀"})).unwrap();
        let mut framed = b"Content-Type: application/vscode-jsonrpc; charset=utf-8\r\n".to_vec();
        framed.extend_from_slice(&buf);
        let mut reader = BufReader::new(&framed[..]);
        assert_eq!(
            read_message(&mut reader).unwrap(),
            Some(json!({"text": "héllo 🚀"}))
        );
        assert_eq!(read_message(&mut reader).unwrap(), None);
        let mut bad = BufReader::new(&b"Content-Length: 50\r\n\r\n{}"[..]);
        assert!(read_message(&mut bad).is_err());
    }

    #[test]
    fn out_of_order_replies_reach_the_right_waiters() {
        let (conn, rx) = fake_server(|reader, writer| {
            let a = read_message(reader).unwrap().unwrap();
            let b = read_message(reader).unwrap().unwrap();
            write_message(
                writer,
                &json!({"jsonrpc":"2.0","method":"window/logMessage","params":{"message":"hi"}}),
            )
            .unwrap();
            write_message(
                writer,
                &json!({"jsonrpc":"2.0","id": 99,"method":"workspace/configuration","params":{}}),
            )
            .unwrap();
            write_message(
                writer,
                &json!({"jsonrpc":"2.0","id": b["id"],"result":"second"}),
            )
            .unwrap();
            write_message(
                writer,
                &json!({"jsonrpc":"2.0","id": a["id"],"error":{"code":-32601,"message":"nope"}}),
            )
            .unwrap();
        });
        let (_, first) = conn.request("a", json!({}));
        let (_, second) = conn.request("b", json!({}));
        smol::block_on(async {
            assert_eq!(second.await.unwrap(), Ok(json!("second")));
            assert_eq!(
                first.await.unwrap(),
                Err(RpcError::Server {
                    code: -32601,
                    message: "nope".into()
                })
            );
            match rx.recv().await.unwrap() {
                Incoming::Notification { method, .. } => assert_eq!(method, "window/logMessage"),
                other => panic!("{other:?}"),
            }
            match rx.recv().await.unwrap() {
                Incoming::Request { id, method, .. } => {
                    assert_eq!(id, json!(99));
                    assert_eq!(method, "workspace/configuration");
                }
                other => panic!("{other:?}"),
            }
        });
    }

    #[test]
    fn cancellation_and_server_exit_fail_waiters() {
        let (conn, rx) = fake_server(|reader, writer| {
            let req = read_message(reader).unwrap().unwrap();
            let cancel = read_message(reader).unwrap().unwrap();
            assert_eq!(cancel["method"], "$/cancelRequest");
            assert_eq!(cancel["params"]["id"], req["id"]);
            // A late reply for the cancelled request must be ignored.
            write_message(
                writer,
                &json!({"jsonrpc":"2.0","id": req["id"],"result": 1}),
            )
            .unwrap();
            let _ = read_message(reader).unwrap();
            // Exit without answering the second request.
        });
        let (id, first) = conn.request("slow", json!({}));
        conn.cancel(id);
        let (_, second) = conn.request("never", json!({}));
        smol::block_on(async {
            assert_eq!(first.await.unwrap(), Err(RpcError::Cancelled));
            assert_eq!(second.await.unwrap(), Err(RpcError::Disconnected));
            loop {
                if let Incoming::Closed = rx.recv().await.unwrap() {
                    break;
                }
            }
        });
        assert_eq!(conn.pending_count(), 0);
    }

    #[test]
    fn requests_after_the_server_exited_fail_at_once() {
        let (conn, rx) = fake_server(|_reader, _writer| {
            // Exit immediately without reading anything.
        });
        smol::block_on(async {
            loop {
                if let Incoming::Closed = rx.recv().await.unwrap() {
                    break;
                }
            }
        });
        let (_, late) = conn.request("textDocument/definition", json!({}));
        let result = smol::block_on(async {
            futures::select! {
                r = futures::FutureExt::fuse(late) => Some(r),
                _ = futures::FutureExt::fuse(smol::Timer::after(std::time::Duration::from_secs(2))) => None,
            }
        });
        assert_eq!(
            result,
            Some(Ok(Err(RpcError::Disconnected))),
            "a late request must not hang"
        );
    }
}
