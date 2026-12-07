use anyhow_compat::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;

mod anyhow_compat {
    pub type Result<T> = std::result::Result<T, String>;
}

#[derive(Debug, Deserialize)]
pub struct BridgeResponse {
    pub id: u64,
    pub ok: bool,
    pub data: Option<Value>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
struct BridgeRequest<'a> {
    id: u64,
    cmd: &'a str,
    #[serde(flatten)]
    params: Value,
}

pub struct Bridge {
    _child: Child,
    stdin: ChildStdin,
    pub rx: Receiver<BridgeResponse>,
    next_id: u64,
}

impl Bridge {
    pub fn spawn(python_exe: &str) -> Result<Self> {
        let mut child = Command::new(python_exe)
            .args(["-m", "anime_sama_api.standalone.bridge"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Impossible de lancer le backend Python ({python_exe}): {e}"))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "stdin indisponible".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "stdout indisponible".to_string())?;

        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(std::result::Result::ok) {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Ok(resp) = serde_json::from_str::<BridgeResponse>(trimmed) {
                    if tx.send(resp).is_err() {
                        break;
                    }
                }
            }
        });

        Ok(Self {
            _child: child,
            stdin,
            rx,
            next_id: 1,
        })
    }

    pub fn send(&mut self, cmd: &str, params: Value) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let req = BridgeRequest { id, cmd, params };
        if let Ok(line) = serde_json::to_string(&req) {
            let _ = writeln!(self.stdin, "{line}");
            let _ = self.stdin.flush();
        }
        id
    }
}
