//! The window tells what the agents said: it is kept for the bell and sent to the linked phones (D76).

use std::sync::mpsc::{self, SyncSender};
use std::sync::Arc;

use capy_core::notices::{Draft, Notice, Notices};
use capy_core::push::{self, Limit};
use capy_core::web_devices::Devices;
use tauri::State;

/// Notices that wait for a slow service. Past this they are only in the bell.
const MAX_WAITING: usize = 32;

pub struct Bell {
    notices: Arc<Notices>,
    sending: SyncSender<Notice>,
}

impl Bell {
    /// One thread sends, one notice after another: a slow service never stops the window.
    pub fn start(notices: Arc<Notices>, devices: Arc<Devices>) -> Arc<Self> {
        let (sender, waiting) = mpsc::sync_channel::<Notice>(MAX_WAITING);
        std::thread::spawn(move || {
            let mut limit = Limit::default();
            for notice in waiting {
                for error in push::send(&devices, &notice, &mut limit) {
                    eprintln!("capy: a notice did not reach a phone: {error}");
                }
            }
        });
        Arc::new(Self { notices, sending: sender })
    }

    fn add(&self, draft: Draft) -> Result<(), String> {
        let _ = self.sending.try_send(self.notices.add(draft)?);
        Ok(())
    }
}

#[tauri::command]
pub async fn notice_add(bell: State<'_, Arc<Bell>>, notice: Draft) -> Result<(), String> {
    let bell = Arc::clone(&bell);
    tauri::async_runtime::spawn_blocking(move || bell.add(notice)).await.map_err(|e| e.to_string())?
}
