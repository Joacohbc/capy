//! Chrome DevTools Protocol over a pair of pipes: JSON messages separated by a NUL byte.
//! No TCP port is ever opened, so no other process can drive the browser.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{json, Value};

/// A bigger message is skipped (a 4K screenshot is a few MB): a page can make some replies as
/// long as it wants, and that must not cost the other pages their browser.
pub const MAX_MESSAGE_BYTES: usize = 64 << 20;
/// Messages waiting for the browser to read them; past this it hangs and new ones fail.
const MAX_QUEUED: usize = 1024;
const CALL_TIMEOUT: Duration = Duration::from_secs(20);

pub(super) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Splits the byte stream into messages, whatever the size of the chunks it arrives in.
#[derive(Default)]
pub struct Decoder {
    buf: Vec<u8>,
    skipping: bool,
}

impl Decoder {
    /// Messages completed by `chunk`. One that is not JSON is skipped; one that passes
    /// [`MAX_MESSAGE_BYTES`] too, and if it was a reply its command fails.
    pub fn push(&mut self, chunk: &[u8]) -> Vec<Value> {
        let mut out = Vec::new();
        let mut rest = chunk;
        while let Some(end) = rest.iter().position(|b| *b == 0) {
            out.extend(self.append(&rest[..end]));
            out.extend(serde_json::from_slice(&self.buf).ok());
            self.buf.clear();
            self.skipping = false;
            rest = &rest[end + 1..];
        }
        out.extend(self.append(rest));
        out
    }

    /// The failure to report when the message just became too big.
    fn append(&mut self, part: &[u8]) -> Option<Value> {
        if self.skipping {
            return None;
        }
        if self.buf.len() + part.len() <= MAX_MESSAGE_BYTES {
            self.buf.extend_from_slice(part);
            return None;
        }
        // Replies start with their number.
        let digits = self.buf.strip_prefix(b"{\"id\":").unwrap_or_default().iter().take_while(|b| b.is_ascii_digit());
        let id = digits.take(19).fold(0u64, |id, b| id * 10 + u64::from(b - b'0'));
        self.buf = Vec::new();
        self.skipping = true;
        (id > 0).then(|| json!({ "id": id, "error": { "message": "la respuesta del navegador es demasiado grande" } }))
    }
}

type Reply = Box<dyn FnOnce(Result<Value, String>) + Send>;

/// Something the browser reported. `session` is empty for browser-wide events.
pub struct Event {
    pub session: String,
    pub method: String,
    pub params: Value,
}

pub struct Client {
    out: SyncSender<Vec<u8>>,
    pending: Mutex<HashMap<u64, Reply>>,
    next: AtomicU64,
    closed: AtomicBool,
}

const GONE: &str = "el navegador se cerró";

impl Client {
    /// Starts the reader and writer threads. `on_event` runs on the reader thread, so it must
    /// never wait for a reply ([`Client::call`]); `on_close` runs once, when the browser is gone.
    pub fn start(
        mut reader: impl Read + Send + 'static,
        mut writer: impl Write + Send + 'static,
        on_event: impl Fn(&Client, Event) + Send + 'static,
        on_close: impl FnOnce() + Send + 'static,
    ) -> Arc<Client> {
        let (out, queue) = mpsc::sync_channel::<Vec<u8>>(MAX_QUEUED);
        let client = Arc::new(Client { out, pending: Mutex::default(), next: AtomicU64::new(1), closed: AtomicBool::new(false) });
        std::thread::spawn(move || {
            for message in queue {
                if writer.write_all(&message).and_then(|()| writer.flush()).is_err() {
                    break;
                }
            }
        });
        let reading = client.clone();
        std::thread::spawn(move || {
            let mut decoder = Decoder::default();
            let mut chunk = vec![0; 64 * 1024];
            loop {
                let n = match reader.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                };
                for message in decoder.push(&chunk[..n]) {
                    reading.receive(message, &on_event);
                }
            }
            reading.close();
            on_close();
        });
        client
    }

    fn receive(&self, mut message: Value, on_event: &impl Fn(&Client, Event)) {
        if let Some(id) = message["id"].as_u64() {
            let Some(reply) = lock(&self.pending).remove(&id) else { return };
            return reply(match message.get("error") {
                Some(e) => Err(e["message"].as_str().unwrap_or("error del navegador").to_owned()),
                None => Ok(message["result"].take()),
            });
        }
        let Some(method) = message["method"].as_str().map(str::to_owned) else { return };
        let session = message["sessionId"].as_str().unwrap_or_default().to_owned();
        on_event(self, Event { session, method, params: message["params"].take() });
    }

    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        let waiting: Vec<Reply> = lock(&self.pending).drain().map(|(_, reply)| reply).collect();
        for reply in waiting {
            reply(Err(GONE.into()));
        }
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// Queues a command without waiting; `reply` runs on the reader thread.
    pub fn send_then(&self, session: &str, method: &str, params: Value, reply: impl FnOnce(Result<Value, String>) + Send + 'static) -> Result<(), String> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut message = json!({ "id": id, "method": method, "params": params });
        if !session.is_empty() {
            message["sessionId"] = session.into();
        }
        let mut bytes = message.to_string().into_bytes();
        bytes.push(0);
        lock(&self.pending).insert(id, Box::new(reply));
        // Checked after registering: `close` either sees this entry or happened before.
        if self.is_closed() || self.out.try_send(bytes).is_err() {
            lock(&self.pending).remove(&id);
            return Err(if self.is_closed() { GONE.into() } else { "el navegador no responde".into() });
        }
        Ok(())
    }

    pub fn send(&self, session: &str, method: &str, params: Value) -> Result<(), String> {
        self.send_then(session, method, params, |_| {})
    }

    /// Sends a command and waits for its result.
    pub fn call(&self, session: &str, method: &str, params: Value) -> Result<Value, String> {
        let (tx, rx) = mpsc::channel();
        self.send_then(session, method, params, move |result| {
            let _ = tx.send(result);
        })?;
        rx.recv_timeout(CALL_TIMEOUT).map_err(|_| "el navegador no respondió a tiempo".to_string())?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_survive_any_chunking_and_garbage() {
        let stream = b"{\"id\":1}\0not json\0{\"method\":\"\xc3\xb1\"}\0{\"id\"";
        for size in [1, 2, 7, stream.len()] {
            let mut d = Decoder::default();
            let got: Vec<Value> = stream.chunks(size).flat_map(|c| d.push(c)).collect();
            assert_eq!(got, vec![json!({ "id": 1 }), json!({ "method": "ñ" })], "chunks of {size}");
            assert_eq!(d.push(b":2}\0"), vec![json!({ "id": 2 })]);
        }
    }

    #[test]
    fn a_huge_message_fails_only_its_command() {
        let mut d = Decoder::default();
        assert!(d.push(b"{\"id\":42,\"result\":\"").is_empty());
        let chunk = vec![b'x'; 8 << 20];
        let failed: Vec<Value> = (0..10).flat_map(|_| d.push(&chunk)).collect();
        assert_eq!(failed.len(), 1, "reported once");
        assert_eq!(failed[0]["id"], 42);
        assert!(failed[0]["error"]["message"].is_string() && d.buf.is_empty());
        assert_eq!(d.push(b"\"}\0{\"id\":43}\0"), vec![json!({ "id": 43 })], "the next one arrives");
    }

    #[test]
    fn a_closed_browser_fails_calls_instead_of_hanging() {
        let (reader, theirs) = std::io::pipe().unwrap();
        let (_unread, writer) = std::io::pipe().unwrap();
        let (closed_tx, closed) = mpsc::channel();
        let client = Client::start(reader, writer, |_, _| {}, move || closed_tx.send(()).unwrap());
        let waiting = client.clone();
        let call = std::thread::spawn(move || waiting.call("", "Browser.getVersion", json!({})));
        std::thread::sleep(Duration::from_millis(50));
        drop(theirs);
        assert_eq!(call.join().unwrap(), Err(GONE.to_string()));
        closed.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(client.send("", "Page.enable", json!({})), Err(GONE.to_string()));
    }
}
