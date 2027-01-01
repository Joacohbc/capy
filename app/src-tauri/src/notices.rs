//! The window tells what the agents said: it is kept for the bell and sent to the linked phones (D76).

use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use capy_core::notices::{Draft, Notice, Notices};
use capy_core::push::{self, Limit};
use capy_core::web_devices::Devices;
use tauri::State;

pub struct Bell {
    notices: Arc<Notices>,
    sending: Mutex<(Limit, Sender<Notice>)>,
}

impl Bell {
    /// One thread sends, one notice after another: a slow service never stops the window.
    pub fn start(notices: Arc<Notices>, devices: Arc<Devices>) -> Arc<Self> {
        let (sender, waiting) = mpsc::channel::<Notice>();
        std::thread::spawn(move || {
            for notice in waiting {
                for error in push::send(&devices, &notice) {
                    eprintln!("capy: a notice did not reach a phone: {error}");
                }
            }
        });
        Arc::new(Self { notices, sending: Mutex::new((Limit::default(), sender)) })
    }

    fn add(&self, draft: Draft) -> Result<(), String> {
        let notice = self.notices.add(draft)?;
        let mut sending = self.sending.lock().unwrap_or_else(|e| e.into_inner());
        if sending.0.take(Instant::now()) {
            let _ = sending.1.send(notice);
        }
        Ok(())
    }
}

#[tauri::command]
pub async fn notice_add(bell: State<'_, Arc<Bell>>, notice: Draft) -> Result<(), String> {
    let bell = Arc::clone(&bell);
    tauri::async_runtime::spawn_blocking(move || bell.add(notice)).await.map_err(|e| e.to_string())?
}
