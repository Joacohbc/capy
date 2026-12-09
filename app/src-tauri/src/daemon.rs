//! How the desktop reaches the `capyd` of an SSH host: `ssh … capyd --stdio` through the shared
//! `ControlMaster`, with capy's askpass. The client itself lives in `capy_host::daemon`.

use std::io::Read;
use std::process::Stdio;
use std::sync::{Arc, Mutex};

use capy_core::ssh::{build_ssh_command, control_dir, ensure_control_dir, SshTarget};
use capy_host::daemon::{DaemonEndpoint, Transport};
use capy_host::state::lock;
use serde_json::json;
use tauri::{AppHandle, Emitter};

use crate::askpass::AskpassServer;

pub struct SshDaemon {
    pub host: String,
    pub target: SshTarget,
    pub capyd_path: String,
    pub askpass: Arc<AskpassServer>,
    pub app: AppHandle,
}

impl DaemonEndpoint for SshDaemon {
    fn host(&self) -> &str {
        &self.host
    }

    fn connect(&self) -> Result<Transport, String> {
        let ctl = control_dir();
        ensure_control_dir(&ctl).map_err(|e| format!("no se pudo preparar el directorio SSH: {e}"))?;
        let mut cmd = build_ssh_command(&self.target, &ctl, &[self.capyd_path.as_str(), "--stdio"], Some(self.askpass.env_pair()));
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| format!("no se pudo iniciar ssh: {e}"))?;
        let stdin = child.stdin.take().ok_or("ssh sin stdin")?;
        let stdout = child.stdout.take().ok_or("ssh sin stdout")?;
        let stderr = child.stderr.take();
        let buf = Arc::new(Mutex::new(String::new()));
        if let Some(mut err_pipe) = stderr {
            let b = buf.clone();
            std::thread::spawn(move || {
                let mut s = String::new();
                let _ = err_pipe.read_to_string(&mut s);
                *lock(&b) = s;
            });
        }
        Ok(Transport { reader: Box::new(stdout), writer: Box::new(stdin), child: Some(child), stderr: Some(buf) })
    }

    fn status(&self, status: &str, message: Option<&str>) {
        let _ = self.app.emit("ssh-status", json!({ "host": self.host, "status": status, "message": message }));
    }
}
