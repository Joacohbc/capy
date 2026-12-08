//! A stream of events from a command back to the UI that called it (terminal output, search
//! results, agent changes). Each transport builds one from its own mechanism: a Tauri `Channel`
//! on the desktop, a channel id over the web socket in `capy-web`.

use std::sync::Arc;

use serde_json::Value;

#[derive(Clone)]
pub struct Channel(Arc<dyn Fn(Value) -> bool + Send + Sync>);

impl Channel {
    /// `send` returns `false` once the UI side is gone.
    pub fn new(send: impl Fn(Value) -> bool + Send + Sync + 'static) -> Self {
        Self(Arc::new(send))
    }

    pub fn send(&self, event: Value) -> bool {
        (self.0)(event)
    }
}

impl std::fmt::Debug for Channel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Channel")
    }
}
