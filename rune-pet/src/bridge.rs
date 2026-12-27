//! 与 OpenCode 桌面宿主（oc-pet host）的 bridge 协议客户端。
//!
//! 向 stdout 写 `dsh-pet-bridge:{id,method,url,body,cb}`，宿主把应答 POST 到本进程的
//! 本地回调 HTTP 端口；这样宿主无需为 Rune 额外开放端口。

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use rune::rune_json::{Value, json, parse_owned, to_string};

#[derive(Clone, Debug)]
pub struct BridgeResponse {
    pub body: Option<Value>,
    /// 素材类应答：宿主只给磁盘绝对路径（`{ id, status, contentType, file }`）。
    pub file: Option<String>,
}

impl BridgeResponse {
    pub fn json(&self) -> Option<&Value> {
        self.body.as_ref()
    }
}

type QuitHandler = Box<dyn Fn() + Send + Sync>;

pub struct Bridge {
    next_id: AtomicU64,
    pending: Mutex<HashMap<u64, mpsc::Sender<BridgeResponse>>>,
    callback_url: String,
    write_lock: Mutex<()>,
    quit_handler: Mutex<Option<QuitHandler>>,
}

impl Bridge {
    pub fn connect() -> Arc<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("oc-pet bridge callback bind");
        let port = listener.local_addr().expect("bridge callback addr").port();
        let callback_url = format!("http://127.0.0.1:{port}/respond");
        eprintln!("bridge callback: http://127.0.0.1:{port}/respond");
        let bridge = Arc::new(Self {
            next_id: AtomicU64::new(1),
            pending: Mutex::new(HashMap::new()),
            callback_url,
            write_lock: Mutex::new(()),
            quit_handler: Mutex::new(None),
        });
        let accept_bridge = Arc::clone(&bridge);
        std::thread::Builder::new()
            .name("oc-pet-bridge-callback".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    let Ok(stream) = stream else { break };
                    let b = Arc::clone(&accept_bridge);
                    std::thread::spawn(move || handle_callback(stream, &b));
                }
            })
            .ok();
        bridge
    }

    pub fn get(&self, path: &str) -> Result<BridgeResponse, String> {
        self.request("GET", path, None)
    }

    pub fn post(&self, path: &str, body: Option<Value>) -> Result<BridgeResponse, String> {
        self.request("POST", path, body)
    }

    /// 宿主收到配置变更时通过 POST /quit 请桌宠优雅退出；这里登记退出动作（AppHandle::quit）。
    pub fn set_quit_handler(&self, handler: impl Fn() + Send + Sync + 'static) {
        *self.quit_handler.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(handler));
    }

    fn request_quit(&self) {
        let handler = self
            .quit_handler
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(handler) = handler {
            handler();
        } else {
            std::process::exit(0);
        }
    }

    pub fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> Result<BridgeResponse, String> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, tx);
        let body_text = body
            .as_ref()
            .map(|v| to_string(v).unwrap_or_else(|_| "{}".into()));
        let payload = json!({
            "id": id,
            "method": method,
            "url": path,
            "body": body_text,
            "cb": self.callback_url.clone(),
        });
        let line = match to_string(&payload) {
            Ok(s) => s,
            Err(e) => {
                self.pending
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&id);
                return Err(format!("bridge encode failed: {e}"));
            }
        };
        {
            let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut out = std::io::stdout().lock();
            if writeln!(out, "dsh-pet-bridge:{line}").is_err() || out.flush().is_err() {
                self.pending
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&id);
                return Err("bridge stdout write failed".into());
            }
        }
        match rx.recv_timeout(Duration::from_secs(40)) {
            Ok(resp) => Ok(resp),
            Err(_) => {
                self.pending
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&id);
                Err(format!("bridge timeout: {method} {path}"))
            }
        }
    }

    fn resolve(&self, raw: &str) {
        let Ok(value) = parse_owned(raw) else { return };
        let Some(id) = value.get("id").and_then(Value::as_u64) else {
            return;
        };
        let body = match value.get("body") {
            Some(Value::String(s)) if !s.is_empty() => parse_owned(s)
                .ok()
                .or_else(|| Some(Value::String(s.clone()))),
            Some(Value::String(_)) | Some(Value::Null) | None => None,
            Some(other) => Some(other.clone()),
        };
        let file = value
            .get("file")
            .and_then(Value::as_str)
            .map(|s| s.to_string());
        let resp = BridgeResponse { body, file };
        let sender = self
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
        if let Some(sender) = sender {
            let _ = sender.send(resp);
        }
    }
}

fn handle_callback(mut stream: TcpStream, bridge: &Bridge) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let header_end;
    loop {
        match stream.read(&mut tmp) {
            Ok(0) => return,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = find_header_end(&buf) {
                    header_end = pos;
                    break;
                }
                if buf.len() > 256 * 1024 {
                    return;
                }
            }
            Err(_) => return,
        }
    }
    let headers = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let request_path = headers
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or("/")
        .to_string();
    let mut content_length = 0usize;
    let mut token_ok = std::env::var("DSH_PET_CALLBACK_TOKEN")
        .map(|v| v.is_empty())
        .unwrap_or(true);
    let expected_token = std::env::var("DSH_PET_CALLBACK_TOKEN").unwrap_or_default();
    for line in headers.lines().skip(1) {
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse().unwrap_or(0);
            }
            if name.trim().eq_ignore_ascii_case("x-dsh-pet-helper-token") {
                token_ok = value.trim() == expected_token;
            }
        }
    }
    if request_path.starts_with("/quit") {
        let accepted = token_ok;
        let reply: &[u8] = if accepted {
            b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
        } else {
            b"HTTP/1.1 403 Forbidden\r\nContent-Type: text/plain\r\nContent-Length: 9\r\nConnection: close\r\n\r\nforbidden"
        };
        let _ = stream.write_all(reply);
        let _ = stream.flush();
        if accepted {
            bridge.request_quit();
        }
        return;
    }
    let body_start = header_end + 4;
    while buf.len() < body_start + content_length {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
            Err(_) => break,
        }
    }
    let body_end = (body_start + content_length).min(buf.len());
    let body = String::from_utf8_lossy(&buf[body_start..body_end]).to_string();
    bridge.resolve(&body);

    let reply = b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
    let _ = stream.write_all(reply);
    let _ = stream.flush();
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_http_header_terminator() {
        let raw = b"POST /respond HTTP/1.1\r\nContent-Length: 2\r\n\r\n{}";
        let pos = find_header_end(raw).expect("header end");
        assert_eq!(&raw[..pos], b"POST /respond HTTP/1.1\r\nContent-Length: 2");
        assert!(find_header_end(b"partial header").is_none());
    }

    #[test]
    fn response_json_exposes_body() {
        let resp = BridgeResponse {
            body: Some(json!({ "ok": true })),
            file: None,
        };
        assert_eq!(
            resp.json().and_then(|v| v.get("ok")),
            Some(&Value::Bool(true))
        );
    }
}
