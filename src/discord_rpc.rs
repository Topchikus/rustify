use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

const EMBEDDED_APP_ID: &str = "1577712456279654492";

pub fn embedded_app_id() -> &'static str {
    EMBEDDED_APP_ID
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresenceSnapshot {
    pub app_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover_url: Option<String>,
    pub current_lyric: Option<String>,
    pub is_playing: bool,
    pub position_secs: u64,
    pub duration_secs: u64,
}

fn clip_str(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else if max_chars > 1 {
        let mut out: String = s.chars().take(max_chars - 1).collect();
        out.push('…');
        out
    } else {
        String::new()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscordRpcStatus {
    Connecting,
    Connected,
    PermissionDenied,
    NotRunning,
    Error(String),
}

#[derive(Clone)]
pub struct DiscordRpcClient {
    desired: Arc<Mutex<Option<PresenceSnapshot>>>,
    status: Arc<Mutex<DiscordRpcStatus>>,
}

impl DiscordRpcClient {
    pub fn start() -> Self {
        let desired = Arc::new(Mutex::new(None));
        let status = Arc::new(Mutex::new(DiscordRpcStatus::Connecting));
        #[cfg(windows)]
        {
            let shared = desired.clone();
            let st = status.clone();
            let _ = std::thread::Builder::new()
                .name("discord-rpc".into())
                .spawn(move || run_rpc_worker(shared, st));
        }
        Self { desired, status }
    }

    pub fn update(&self, snap: Option<PresenceSnapshot>) {
        if let Ok(mut g) = self.desired.lock() {
            *g = snap;
        }
    }

    pub fn status(&self) -> DiscordRpcStatus {
        self.status
            .lock()
            .map(|g| g.clone())
            .unwrap_or(DiscordRpcStatus::Connecting)
    }
}

pub fn encode_ipc_frame(opcode: u32, payload_json: &str) -> Vec<u8> {
    let bytes = payload_json.as_bytes();
    let mut out = Vec::with_capacity(8 + bytes.len());
    out.extend_from_slice(&opcode.to_le_bytes());
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(bytes);
    out
}

pub fn build_activity_payload(pid: u32, snap: Option<&PresenceSnapshot>) -> String {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();

    let activity = match snap {
        Some(s) if !s.title.is_empty() => {
            let now_s = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let active_lyric = s
                .current_lyric
                .as_deref()
                .map(str::trim)
                .filter(|l| !l.is_empty());

            let (details, state) = if s.is_playing {
                if let Some(line) = active_lyric {
                    let det = if s.artist.is_empty() {
                        clip_str(&s.title, 120)
                    } else {
                        clip_str(&format!("{} — {}", s.title, s.artist), 120)
                    };
                    let st = clip_str(&format!("♪ {line}"), 120);
                    (det, st)
                } else {
                    (
                        clip_str(&s.title, 120),
                        if s.artist.is_empty() {
                            "Rustify".to_string()
                        } else {
                            clip_str(&s.artist, 120)
                        },
                    )
                }
            } else {
                (
                    clip_str(&s.title, 120),
                    if s.artist.is_empty() {
                        "На паузе • Rustify".to_string()
                    } else {
                        clip_str(&format!("{} • На паузе", s.artist), 120)
                    },
                )
            };

            let large_img = s
                .cover_url
                .as_deref()
                .map(str::trim)
                .filter(|u| !u.is_empty())
                .unwrap_or("spotify_rust");
            let large_txt = if s.album.is_empty() {
                "Rustify".to_string()
            } else {
                clip_str(&format!("{} • Rustify", s.album), 120)
            };

            let mut act = serde_json::json!({
                "type": 2,
                "details": details,
                "state": state,
                "assets": {
                    "large_image": large_img,
                    "large_text": large_txt,
                    "small_image": "spotify_rust",
                    "small_text": if s.is_playing { "Rustify" } else { "Пауза • Rustify" },
                },
                "buttons": [
                    {
                        "label": "Download Rustify",
                        "url": "https://github.com/Topchikus/rustify"
                    }
                ],
            });
            if s.is_playing && s.duration_secs > 0 {
                let start = now_s.saturating_sub(s.position_secs);
                let end = start.saturating_add(s.duration_secs);
                act["timestamps"] = serde_json::json!({
                    "start": start,
                    "end": end,
                });
            }
            act
        }
        _ => serde_json::Value::Null,
    };

    serde_json::json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": pid,
            "activity": activity,
        },
        "nonce": format!("{nonce}"),
    })
    .to_string()
}

#[cfg(windows)]
fn set_rpc_status(st: &Arc<Mutex<DiscordRpcStatus>>, next: DiscordRpcStatus) {
    if let Ok(mut g) = st.lock() {
        *g = next;
    }
}

#[cfg(windows)]
fn read_ipc_frame(f: &mut std::fs::File) -> Result<(u32, String), String> {
    use std::io::Read;
    let mut hdr = [0u8; 8];
    f.read_exact(&mut hdr).map_err(|e| e.to_string())?;
    let op = u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
    let len = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as usize;
    let mut body = vec![0u8; len.min(16384)];
    if !body.is_empty() {
        f.read_exact(&mut body).map_err(|e| e.to_string())?;
    }
    Ok((op, String::from_utf8_lossy(&body).to_string()))
}

#[cfg(windows)]
fn run_rpc_worker(
    desired: Arc<Mutex<Option<PresenceSnapshot>>>,
    status: Arc<Mutex<DiscordRpcStatus>>,
) {
    use std::fs::{File, OpenOptions};
    use std::io::{ErrorKind, Write};
    use std::thread;
    use std::time::{Duration, Instant};

    let pid = std::process::id();
    let mut pipe: Option<File> = None;
    let mut active_app_id = String::new();
    let mut last_sent_key = String::new();
    let mut last_track_key = String::new();
    let mut last_sent_at = Instant::now() - Duration::from_secs(10);
    let mut logged_state = String::new();
    let mut has_sent_activity = false;

    loop {
        thread::sleep(Duration::from_millis(450));
        let snap_opt = desired.lock().ok().and_then(|g| g.clone());
        let target_app_id = snap_opt
            .as_ref()
            .map(|s| s.app_id.trim().to_string())
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| EMBEDDED_APP_ID.to_string());

        if target_app_id != active_app_id && !active_app_id.is_empty() {
            pipe = None;
            last_sent_key.clear();
            last_track_key.clear();
            has_sent_activity = false;
        }

        if pipe.is_none() {
            let mut saw_denied = false;
            let mut last_err = String::new();
            for idx in 0..10 {
                let path = format!(r"\\.\pipe\discord-ipc-{idx}");
                match OpenOptions::new().read(true).write(true).open(&path) {
                    Ok(mut f) => {
                        let hs = serde_json::json!({
                            "v": 1,
                            "client_id": target_app_id,
                        })
                        .to_string();
                        let frame = encode_ipc_frame(0, &hs);
                        if let Err(e) = f.write_all(&frame) {
                            last_err = format!("handshake write failed: {e}");
                            continue;
                        }
                        match read_ipc_frame(&mut f) {
                            Ok((op, body)) => {
                                if op == 2 || body.contains("\"evt\":\"ERROR\"") {
                                    last_err = format!("handshake rejected (op={op}): {body}");
                                    crate::api::app_log(&format!("discord_rpc: {last_err}"));
                                    set_rpc_status(&status, DiscordRpcStatus::Error(last_err.clone()));
                                    continue;
                                }
                                crate::api::app_log(&format!("discord_rpc: connected to {path}"));
                                logged_state = "connected".into();
                                active_app_id = target_app_id.clone();
                                set_rpc_status(&status, DiscordRpcStatus::Connected);
                                pipe = Some(f);
                                break;
                            }
                            Err(e) => {
                                last_err = format!("handshake read failed: {e}");
                                continue;
                            }
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                        saw_denied = true;
                    }
                    Err(e) if e.kind() != ErrorKind::NotFound => {
                        last_err = e.to_string();
                    }
                    Err(_) => {}
                }
            }
            if pipe.is_none() {
                if saw_denied {
                    set_rpc_status(&status, DiscordRpcStatus::PermissionDenied);
                    if logged_state != "denied" {
                        crate::api::app_log(
                            "discord_rpc: Access Denied on \\\\.\\pipe\\discord-ipc-0 (Discord is running as Administrator; run Discord normally or Rustify as Admin)",
                        );
                        logged_state = "denied".into();
                    }
                } else if !last_err.is_empty() {
                    set_rpc_status(&status, DiscordRpcStatus::Error(last_err.clone()));
                    if logged_state != last_err {
                        crate::api::app_log(&format!("discord_rpc: connect err: {last_err}"));
                        logged_state = last_err;
                    }
                } else {
                    set_rpc_status(&status, DiscordRpcStatus::NotRunning);
                    if logged_state != "not_running" {
                        crate::api::app_log("discord_rpc: waiting for Discord desktop IPC pipe");
                        logged_state = "not_running".into();
                    }
                }
                thread::sleep(Duration::from_secs(4));
                continue;
            }
        }

        if snap_opt.is_none() && !has_sent_activity {
            continue;
        }

        let (track_key, key) = match &snap_opt {
            Some(s) => (
                format!("{}|{}|{}|{}", s.app_id, s.title, s.artist, s.is_playing),
                format!(
                    "{}|{}|{}|{}|{}|{}|{}",
                    s.app_id,
                    s.title,
                    s.artist,
                    s.current_lyric.as_deref().unwrap_or(""),
                    s.is_playing,
                    s.position_secs / 12,
                    s.duration_secs
                ),
            ),
            None => ("CLEAR".to_string(), "CLEAR".to_string()),
        };
        if key == last_sent_key {
            continue;
        }
        // Send track/play/pause changes immediately; rate-limit live lyric line updates to avoid Discord IPC throttling.
        if track_key == last_track_key && last_sent_at.elapsed() < Duration::from_millis(1500) {
            continue;
        }

        if let Some(f) = pipe.as_mut() {
            let payload = build_activity_payload(pid, snap_opt.as_ref());
            let frame = encode_ipc_frame(1, &payload);
            if f.write_all(&frame).is_err() {
                crate::api::app_log("discord_rpc: pipe write error, reconnecting");
                set_rpc_status(&status, DiscordRpcStatus::Connecting);
                pipe = None;
                last_sent_key.clear();
                last_track_key.clear();
                has_sent_activity = false;
            } else {
                if let Ok((_, reply)) = read_ipc_frame(f) {
                    if reply.contains("\"evt\":\"ERROR\"") {
                        crate::api::app_log(&format!("discord_rpc: SET_ACTIVITY error: {reply}"));
                        set_rpc_status(&status, DiscordRpcStatus::Error(reply));
                    } else if !has_sent_activity {
                        crate::api::app_log("discord_rpc: SET_ACTIVITY ok");
                    }
                }
                last_sent_key = key;
                last_track_key = track_key;
                last_sent_at = Instant::now();
                has_sent_activity = snap_opt.is_some();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_frame_and_listening_activity_encode_cleanly() {
        let snap = PresenceSnapshot {
            app_id: "1577712456279654492".into(),
            title: "Subliminal".into(),
            artist: "Suicidal Tendencies".into(),
            album: "Suicidal Tendencies".into(),
            cover_url: Some("https://i.scdn.co/image/test".into()),
            current_lyric: Some("They're messing with my mind".into()),
            is_playing: true,
            position_secs: 20,
            duration_secs: 188,
        };
        let json_str = build_activity_payload(999, Some(&snap));
        assert!(json_str.contains("\"type\":2"));
        assert!(json_str.contains("Subliminal"));
        assert!(json_str.contains("They're messing with my mind"));
        assert!(json_str.contains("https://github.com/Topchikus/rustify"));
        assert!(json_str.contains("\"label\":\"Download Rustify\""));
        let frame = encode_ipc_frame(1, &json_str);
        assert_eq!(u32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]), 1);
        assert_eq!(
            u32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]) as usize,
            json_str.len()
        );
    }
}
