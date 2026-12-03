use std::collections::VecDeque;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::{broadcast, mpsc, watch};
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::api;
use crate::model::Track;

pub const SOLOIST_DEVICE_NAME: &str = "Spotify Native";
pub const SOLOIST_KEY_URL: &str = "https://developer.spotify.com/dashboard/soloist";

const SOLOIST_CDN: &str = "soloist-builds.spotifycdn.com";
const SOLOIST_ZIP: &str = "soloist_release_windows_x86_64.zip";
const ARCHIVE_LIMIT: usize = 80 * 1024 * 1024;
const EXPANDED_LIMIT: u64 = 160 * 1024 * 1024;
const DAY_SECS: u64 = 86_400;

#[derive(Debug, Clone)]
pub enum AudioUiEvent {
    Status(String),
    NeedsPairing(String),
    Ready(String),
    ProcessId(u32),
    Playing(f32),
    Paused(f32),
    TrackChanged(Track),
    EndOfTrack,
    Error(String),
}

#[derive(Debug, Clone)]
enum SoloistCmd {
    PlayUri(String),
    Resume,
    Pause,
    SeekMs(u32),
    SetVolume(u32),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct BuildMeta {
    version: String,
    built: u64,
    checked: u64,
    digest: String,
}

impl BuildMeta {
    fn exe_path(&self, builds_root: &Path) -> PathBuf {
        builds_root.join(&self.digest).join("soloist.exe")
    }

    fn usable(&self, now: u64) -> bool {
        self.built <= now.saturating_add(DAY_SECS)
            && now < self.built.saturating_add(90 * DAY_SECS)
            && self.digest.len() == 64
            && self.digest.bytes().all(|b| b.is_ascii_hexdigit())
    }

    fn due(&self, now: u64) -> bool {
        now.saturating_sub(self.built) >= 60 * DAY_SECS
            && now.saturating_sub(self.checked) >= DAY_SECS
    }
}

struct AudioEngineInner {
    token: Arc<RwLock<Option<String>>>,
    ready: Arc<AtomicBool>,
    pending_cmds: Arc<Mutex<VecDeque<SoloistCmd>>>,
    cmd_tx: mpsc::UnboundedSender<SoloistCmd>,
    ev_tx: broadcast::Sender<AudioUiEvent>,
    volume_pct: Arc<RwLock<u32>>,
    shutdown_tx: watch::Sender<bool>,
}

impl Drop for AudioEngineInner {
    fn drop(&mut self) {
        let _ = self.shutdown_tx.send(true);
    }
}

#[derive(Clone)]
pub struct AudioEngine {
    inner: Arc<AudioEngineInner>,
}

impl std::fmt::Debug for AudioEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioEngine")
            .field("ready", &self.inner.ready.load(Ordering::Relaxed))
            .finish()
    }
}

fn soloist_root_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("spotify-rust").join("soloist")
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl AudioEngine {
    pub async fn start(
        api_key: String,
        proxy_url: String,
        access_token: Option<String>,
    ) -> Result<Self, String> {
        let trimmed_key = api_key.trim().to_string();
        if trimmed_key.is_empty() {
            return Err("Paste your Spotify Soloist API Key first".into());
        }

        let token = Arc::new(RwLock::new(access_token));
        let ready = Arc::new(AtomicBool::new(false));
        let pending_cmds = Arc::new(Mutex::new(VecDeque::new()));
        let volume_pct = Arc::new(RwLock::new(75_u32));
        let (ev_tx, _) = broadcast::channel(64);
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (shutdown_tx, shutdown_rx) = watch::channel(false);

        let inner = Arc::new(AudioEngineInner {
            token,
            ready,
            pending_cmds,
            cmd_tx,
            ev_tx,
            volume_pct,
            shutdown_tx,
        });

        let sup_inner = inner.clone();
        tokio::spawn(async move {
            run_soloist_supervisor(sup_inner, trimmed_key, proxy_url, cmd_rx, shutdown_rx).await;
        });

        Ok(Self { inner })
    }

    pub fn update_token(&self, new_token: String) {
        if let Ok(mut guard) = self.inner.token.write() {
            *guard = Some(new_token);
        }
    }

    pub fn is_ready(&self) -> bool {
        self.inner.ready.load(Ordering::Relaxed)
    }

    pub fn events(&self) -> broadcast::Receiver<AudioUiEvent> {
        self.inner.ev_tx.subscribe()
    }

    pub fn load_and_play(&self, track_id: &str) {
        if track_id.is_empty() {
            return;
        }
        self.dispatch_cmd(SoloistCmd::PlayUri(format!("spotify:track:{track_id}")));
    }

    pub fn load_context_and_play(&self, context_uri: &str) {
        if context_uri.is_empty() {
            return;
        }
        self.dispatch_cmd(SoloistCmd::PlayUri(context_uri.to_string()));
    }

    pub fn play(&self) {
        self.dispatch_cmd(SoloistCmd::Resume);
    }

    pub fn pause(&self) {
        self.dispatch_cmd(SoloistCmd::Pause);
    }

    pub fn seek_secs(&self, secs: f32) {
        let ms = (secs.max(0.0) * 1000.0) as u32;
        self.dispatch_cmd(SoloistCmd::SeekMs(ms));
    }

    pub fn set_volume(&self, pct: f32) {
        let vol = (pct.clamp(0.0, 100.0).round()) as u32;
        if let Ok(mut guard) = self.inner.volume_pct.write() {
            *guard = vol;
        }
        self.dispatch_cmd(SoloistCmd::SetVolume(vol));
    }

    fn dispatch_cmd(&self, cmd: SoloistCmd) {
        if self.inner.ready.load(Ordering::Relaxed) {
            let _ = self.inner.cmd_tx.send(cmd);
        } else if let Ok(mut q) = self.inner.pending_cmds.lock() {
            if matches!(cmd, SoloistCmd::PlayUri(_) | SoloistCmd::Resume) {
                q.clear();
            }
            q.push_back(cmd);
        }
    }
}

async fn run_soloist_supervisor(
    inner: Arc<AudioEngineInner>,
    api_key: String,
    proxy_url: String,
    mut cmd_rx: mpsc::UnboundedReceiver<SoloistCmd>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let root = soloist_root_dir();
    let builds_dir = root.join("builds");
    let data_dir = root.join("data");
    let cache_dir = data_dir.join("cache");
    let _ = tokio::fs::create_dir_all(&builds_dir).await;
    let _ = tokio::fs::create_dir_all(&cache_dir).await;

    let mut build = match ensure_soloist_build(&builds_dir, &proxy_url, &inner.ev_tx).await {
        Ok(b) => b,
        Err(err) => {
            let _ = inner.ev_tx.send(AudioUiEvent::Error(err));
            return;
        }
    };

    let mut expired_retries = 0_u8;
    loop {
        if *shutdown_rx.borrow() {
            break;
        }

        let _ = inner
            .ev_tx
            .send(AudioUiEvent::Status(format!("Starting Spotify Soloist {}...", build.version)));

        let outcome = run_soloist_instance(
            &inner,
            &builds_dir,
            &data_dir,
            &cache_dir,
            &api_key,
            &proxy_url,
            &build,
            &mut cmd_rx,
            &mut shutdown_rx,
        )
        .await;

        inner.ready.store(false, Ordering::Relaxed);

        match outcome {
            Ok(InstanceExit::Stopped) => break,
            Ok(InstanceExit::Expired) if expired_retries < 2 => {
                expired_retries += 1;
                let _ = inner.ev_tx.send(AudioUiEvent::Status(
                    "Soloist build expired, downloading latest build...".into(),
                ));
                match download_soloist_build(&builds_dir, &proxy_url, &inner.ev_tx).await {
                    Ok(next) => build = next,
                    Err(err) => {
                        let _ = inner.ev_tx.send(AudioUiEvent::Error(err));
                        break;
                    }
                }
            }
            Ok(InstanceExit::Restart) => {
                if *shutdown_rx.borrow() {
                    break;
                }
                tokio::select! {
                    _ = shutdown_rx.changed() => break,
                    _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                }
            }
            Ok(InstanceExit::Expired) => {
                let _ = inner
                    .ev_tx
                    .send(AudioUiEvent::Error("Soloist build expired on Spotify CDN".into()));
                break;
            }
            Err(err) => {
                let _ = inner.ev_tx.send(AudioUiEvent::Error(err));
                break;
            }
        }
    }
}

enum InstanceExit {
    Stopped,
    Expired,
    Restart,
}

#[allow(clippy::too_many_arguments)]
async fn run_soloist_instance(
    inner: &Arc<AudioEngineInner>,
    builds_dir: &Path,
    data_dir: &Path,
    cache_dir: &Path,
    api_key: &str,
    proxy_url: &str,
    build: &BuildMeta,
    cmd_rx: &mut mpsc::UnboundedReceiver<SoloistCmd>,
    shutdown_rx: &mut watch::Receiver<bool>,
) -> Result<InstanceExit, String> {
    for file in ["ws.addr", "ws.port"] {
        let _ = tokio::fs::remove_file(data_dir.join(file)).await;
    }

    let mut cmd = tokio::process::Command::new(build.exe_path(builds_dir));
    cmd.args([
        "--device-name",
        SOLOIST_DEVICE_NAME,
        "--api-key",
        api_key,
        "--ws",
        "127.0.0.1:0",
        "--cache-size",
        "512",
        "--verbose",
    ])
    .arg("--data-dir")
    .arg(data_dir)
    .arg("--cache-dir")
    .arg(cache_dir)
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::piped())
    .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to start soloist.exe: {e}"))?;
    if let Some(pid) = child.id() {
        let _ = inner.ev_tx.send(AudioUiEvent::ProcessId(pid));
    }
    let _job = attach_kill_on_close_job(&child);

    let mut err_buf = Arc::new(Mutex::new(Vec::<String>::new()));
    if let Some(stderr) = child.stderr.take() {
        spawn_log_drain(stderr, Some(err_buf.clone()));
    }
    if let Some(stdout) = child.stdout.take() {
        spawn_log_drain(stdout, Some(err_buf.clone()));
    }

    let port = wait_for_ws_port(&mut child, data_dir, shutdown_rx, &mut err_buf).await?;
    let Some(port) = port else {
        let code = child.try_wait().ok().flatten().and_then(|s| s.code());
        if code == Some(10) {
            return Ok(InstanceExit::Expired);
        }
        return Err(read_recent_error(&err_buf, "Soloist exited before opening local control socket"));
    };

    let (ws, _) = connect_async(format!("ws://127.0.0.1:{port}"))
        .await
        .map_err(|e| format!("Soloist WebSocket connect error: {e}"))?;
    let (mut ws_tx, mut ws_rx) = ws.split();

    send_ws_cmd(&mut ws_tx, json!({"command": "get_auth_state"})).await?;

    let mut logged_in = false;
    let mut needs_pairing = false;
    let mut pair_attempts: u8 = 0;
    let mut was_playing = false;
    let mut manual_pause = false;
    let mut auth_poll = tokio::time::interval(Duration::from_secs(2));
    auth_poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut state_poll = tokio::time::interval(Duration::from_secs(1));
    state_poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut pair_poll = tokio::time::interval(Duration::from_secs(30));
    pair_poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    pair_poll.reset();
    let mut last_build_check = build.checked;

    if build.due(now_secs()) {
        let bdir = builds_dir.to_path_buf();
        let pxy = proxy_url.to_string();
        let ev = inner.ev_tx.clone();
        last_build_check = now_secs();
        tokio::spawn(async move {
            let _ = download_soloist_build(&bdir, &pxy, &ev).await;
        });
    }
    let _ = last_build_check;

    loop {
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    let _ = ws_tx.close().await;
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    return Ok(InstanceExit::Stopped);
                }
            }
            exit = child.wait() => {
                let code = exit.ok().and_then(|s| s.code());
                if code == Some(10) {
                    return Ok(InstanceExit::Expired);
                }
                if !logged_in {
                    return Err(read_recent_error(&err_buf, "Soloist stopped — check your Soloist API key"));
                }
                return Ok(InstanceExit::Restart);
            }
            _ = auth_poll.tick(), if !logged_in => {
                let _ = send_ws_cmd(&mut ws_tx, json!({"command": "get_auth_state"})).await;
            }
            _ = pair_poll.tick(), if !logged_in && needs_pairing && pair_attempts < 1 && !api::is_rate_limited() => {
                let tok_opt = inner.token.read().ok().and_then(|g| g.clone());
                if let Some(tok) = tok_opt {
                    pair_attempts += 1;
                    let pxy = proxy_url.to_string();
                    tokio::spawn(async move {
                        let _ = try_auto_transfer_to_soloist(&tok, &pxy).await;
                    });
                }
            }
            _ = state_poll.tick(), if logged_in && was_playing => {
                let _ = send_ws_cmd(&mut ws_tx, json!({"command": "get_state"})).await;
            }
            Some(cmd) = cmd_rx.recv() => {
                if matches!(cmd, SoloistCmd::Pause) {
                    manual_pause = true;
                } else if matches!(cmd, SoloistCmd::PlayUri(_) | SoloistCmd::Resume) {
                    manual_pause = false;
                }
                if let Err(e) = send_ws_cmd(&mut ws_tx, soloist_cmd_json(cmd)).await {
                    let _ = inner.ev_tx.send(AudioUiEvent::Error(e));
                }
            }
            incoming = ws_rx.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        if let Ok(val) = serde_json::from_str::<Value>(text.as_str()) {
                            let kind = val["type"].as_str().unwrap_or_default();
                            match kind {
                                "auth_state" => {
                                    let is_auth = val["logged_in"].as_bool().unwrap_or(false);
                                    if is_auth && !logged_in {
                                        logged_in = true;
                                        needs_pairing = false;
                                        inner.ready.store(true, Ordering::Relaxed);
                                        let _ = inner.ev_tx.send(AudioUiEvent::Ready(build.version.clone()));
                                        let vol = inner.volume_pct.read().map(|v| *v).unwrap_or(75);
                                        let _ = send_ws_cmd(&mut ws_tx, json!({"command":"set_volume","volume":vol})).await;
                                        let _ = send_ws_cmd(&mut ws_tx, json!({"command":"get_state"})).await;
                                        let queued: Vec<SoloistCmd> = inner
                                            .pending_cmds
                                            .lock()
                                            .map(|mut q| q.drain(..).collect())
                                            .unwrap_or_default();
                                        for c in queued {
                                            if matches!(c, SoloistCmd::PlayUri(_) | SoloistCmd::Resume) {
                                                manual_pause = false;
                                            }
                                            let _ = send_ws_cmd(&mut ws_tx, soloist_cmd_json(c)).await;
                                        }
                                    } else if !is_auth && !logged_in {
                                        if !needs_pairing {
                                            needs_pairing = true;
                                            pair_poll.reset();
                                        }
                                        let _ = inner.ev_tx.send(AudioUiEvent::NeedsPairing(
                                            SOLOIST_DEVICE_NAME.into(),
                                        ));
                                    }
                                }
                                "playback_state" | "playback_changed" | "track_changed" | "position_sync" => {
                                    if let Some(tr) = parse_soloist_track(&val["item"]) {
                                        let _ = inner.ev_tx.send(AudioUiEvent::TrackChanged(tr));
                                    }
                                    if let Some(status) = val["status"].as_str() {
                                        let pos_secs = compute_pos_ms(&val) as f32 / 1000.0;
                                        match status {
                                            "playing" => {
                                                was_playing = true;
                                                manual_pause = false;
                                                let _ = inner.ev_tx.send(AudioUiEvent::Playing(pos_secs));
                                            }
                                            "buffering" => {
                                                was_playing = false;
                                                manual_pause = false;
                                            }
                                            "paused" => {
                                                was_playing = false;
                                                let _ = inner.ev_tx.send(AudioUiEvent::Paused(pos_secs));
                                            }
                                            "idle" => {
                                                let finished = was_playing && !manual_pause;
                                                was_playing = false;
                                                let _ = inner.ev_tx.send(AudioUiEvent::Paused(0.0));
                                                if finished {
                                                    let _ = inner.ev_tx.send(AudioUiEvent::EndOfTrack);
                                                }
                                            }
                                            _ => {}
                                        }
                                    } else if kind == "position_sync" && was_playing {
                                        let pos_secs = compute_pos_ms(&val) as f32 / 1000.0;
                                        let _ = inner.ev_tx.send(AudioUiEvent::Playing(pos_secs));
                                    }
                                }
                                "error" => {
                                    if let Some(msg) = val["message"].as_str() {
                                        let _ = inner
                                            .ev_tx
                                            .send(AudioUiEvent::Error(format!("Soloist: {msg}")));
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    Some(Ok(Message::Ping(p))) => {
                        let _ = ws_tx.send(Message::Pong(p)).await;
                    }
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => {
                        return Ok(InstanceExit::Restart);
                    }
                    _ => {}
                }
            }
        }
    }
}

fn soloist_cmd_json(cmd: SoloistCmd) -> Value {
    match cmd {
        SoloistCmd::PlayUri(uri) => json!({"command": "play", "uri": uri}),
        SoloistCmd::Resume => json!({"command": "play"}),
        SoloistCmd::Pause => json!({"command": "pause"}),
        SoloistCmd::SeekMs(position_ms) => json!({"command": "seek", "position_ms": position_ms}),
        SoloistCmd::SetVolume(volume) => json!({"command": "set_volume", "volume": volume.min(100)}),
    }
}

async fn send_ws_cmd<S>(ws_tx: &mut S, mut body: Value) -> Result<(), String>
where
    S: SinkExt<Message> + Unpin,
    S::Error: std::fmt::Display,
{
    body["type"] = json!("command");
    ws_tx
        .send(Message::Text(body.to_string().into()))
        .await
        .map_err(|e| format!("Soloist WS write error: {e}"))
}

fn compute_pos_ms(state: &Value) -> u64 {
    let pos = &state["position"];
    let base = pos["position_ms"].as_u64().unwrap_or(0);
    let ts = pos["timestamp_ms"].as_u64().unwrap_or(0);
    let speed = pos["speed"].as_f64().unwrap_or(0.0).clamp(0.0, 4.0);
    if ts == 0 || speed == 0.0 {
        return base;
    }
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let elapsed = now_ms.saturating_sub(ts);
    base.saturating_add((elapsed as f64 * speed) as u64)
}

fn parse_soloist_track(entity: &Value) -> Option<Track> {
    if entity.is_null() {
        return None;
    }
    let uri = entity["uri"].as_str()?;
    let id = uri.rsplit(':').next()?.to_string();
    if id.is_empty() {
        return None;
    }
    let dec = &entity["decorations"];
    let title = dec["identity"]["name"].as_str().unwrap_or("").to_string();
    if title.is_empty() {
        return None;
    }
    let duration_secs = (dec["playback"]["duration_ms"].as_u64().unwrap_or(0) / 1000) as u32;
    let mut artist_names = Vec::new();
    let mut first_artist_id = None;
    if let Some(creators) = dec["creators"].as_array() {
        for c in creators {
            let ent = &c["entity"];
            if let Some(name) = ent["decorations"]["identity"]["name"].as_str() {
                artist_names.push(name.to_string());
            }
            if first_artist_id.is_none() {
                first_artist_id = ent["uri"]
                    .as_str()
                    .and_then(|u| u.rsplit(':').next())
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
            }
        }
    }
    let parent = &dec["parent"]["entity"];
    let album = parent["decorations"]["identity"]["name"]
        .as_str()
        .unwrap_or("")
        .to_string();
    let album_id = parent["uri"]
        .as_str()
        .and_then(|u| u.rsplit(':').next())
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let cover_url = dec["visual_identity"]["cover"]
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .find(|img| img["size"].as_str() == Some("xlarge"))
                .or_else(|| arr.iter().find(|img| img["size"].as_str() == Some("large")))
                .or_else(|| arr.first())
                .and_then(|img| img["url"].as_str())
                .map(|s| api::upgrade_cover_url(s.to_owned()))
        });

    Some(Track {
        id,
        title,
        artist: artist_names.join(", "),
        artist_id: first_artist_id,
        album,
        album_id,
        duration_secs,
        liked: false,
        cover_url,
    })
}

async fn try_auto_transfer_to_soloist(token: &str, proxy_url: &str) -> Result<(), String> {
    if api::is_rate_limited() {
        return Ok(());
    }
    api::app_log("player: checking Spotify Connect devices for pairing");
    let client = api::build_http_client(proxy_url)?;
    let resp = client
        .get("https://api.spotify.com/v1/me/player/devices")
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        let ra_raw = resp
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .trim()
            .to_string();
        let ra_parsed = ra_raw.parse::<u64>().unwrap_or(30);
        let body_txt = resp.text().await.unwrap_or_default();
        let snippet: String = body_txt.replace(['\r', '\n'], " ").chars().take(180).collect();
        api::note_rate_limit(
            ra_parsed,
            "https://api.spotify.com/v1/me/player/devices",
            &ra_raw,
            &snippet,
        );
        return Ok(());
    }
    if !status.is_success() {
        api::app_log(&format!("player: devices HTTP {status}"));
        return Ok(());
    }
    let json: Value = resp.json().await.map_err(|e| e.to_string())?;
    let dev_id = json["devices"].as_array().and_then(|list| {
        list.iter()
            .find(|d| d["name"].as_str() == Some(SOLOIST_DEVICE_NAME))
            .and_then(|d| d["id"].as_str())
            .map(str::to_owned)
    });
    if let Some(id) = dev_id {
        api::app_log("player: auto-transferring Spotify playback to Rustify Audio");
        let _ = client
            .put("https://api.spotify.com/v1/me/player")
            .bearer_auth(token)
            .json(&json!({"device_ids": [id], "play": false}))
            .send()
            .await;
    }
    Ok(())
}

async fn wait_for_ws_port(
    child: &mut tokio::process::Child,
    data_dir: &Path,
    shutdown_rx: &mut watch::Receiver<bool>,
    _err_buf: &mut Arc<Mutex<Vec<String>>>,
) -> Result<Option<u16>, String> {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if *shutdown_rx.borrow() {
            let _ = child.kill().await;
            return Ok(None);
        }
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            return Ok(None);
        }
        if let Ok(port_str) = tokio::fs::read_to_string(data_dir.join("ws.port")).await {
            if let Ok(port) = port_str.trim().parse::<u16>() {
                if port > 0 {
                    if let Ok(addr) = tokio::fs::read_to_string(data_dir.join("ws.addr")).await {
                        if addr.trim() == "127.0.0.1" {
                            return Ok(Some(port));
                        }
                    }
                }
            }
        }
        tokio::select! {
            _ = shutdown_rx.changed() => return Ok(None),
            _ = tokio::time::sleep(Duration::from_millis(100)) => {}
        }
    }
    Err("Soloist took too long to open its local WebSocket".into())
}

fn spawn_log_drain<R: tokio::io::AsyncRead + Unpin + Send + 'static>(
    reader: R,
    err_buf: Option<Arc<Mutex<Vec<String>>>>,
) {
    tokio::spawn(async move {
        use tokio::io::AsyncBufReadExt;
        let mut lines = tokio::io::BufReader::new(reader).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if let Some(buf) = &err_buf {
                if let Ok(mut g) = buf.lock() {
                    if g.len() >= 12 {
                        g.remove(0);
                    }
                    g.push(line);
                }
            }
        }
    });
}

fn read_recent_error(buf: &Arc<Mutex<Vec<String>>>, fallback: &str) -> String {
    if let Ok(g) = buf.lock() {
        for line in g.iter().rev() {
            let lower = line.to_ascii_lowercase();
            if lower.contains("invalid") || lower.contains("error") || lower.contains("expired") {
                return format!("{fallback}: {line}");
            }
        }
    }
    fallback.to_string()
}

async fn ensure_soloist_build(
    builds_dir: &Path,
    proxy_url: &str,
    ev_tx: &broadcast::Sender<AudioUiEvent>,
) -> Result<BuildMeta, String> {
    let ptr = builds_dir.join("current.json");
    if let Ok(bytes) = tokio::fs::read(&ptr).await {
        if let Ok(meta) = serde_json::from_slice::<BuildMeta>(&bytes) {
            if meta.usable(now_secs()) {
                let exe = meta.exe_path(builds_dir);
                if let Ok(exe_bytes) = tokio::fs::read(&exe).await {
                    if format!("{:x}", Sha256::digest(&exe_bytes)) == meta.digest {
                        return Ok(meta);
                    }
                }
            }
        }
    }
    download_soloist_build(builds_dir, proxy_url, ev_tx).await
}

async fn download_soloist_build(
    builds_dir: &Path,
    proxy_url: &str,
    ev_tx: &broadcast::Sender<AudioUiEvent>,
) -> Result<BuildMeta, String> {
    let _ = ev_tx.send(AudioUiEvent::Status(
        "Downloading official Spotify Soloist (~9 MB)...".into(),
    ));

    let client = api::build_http_client(proxy_url)?;
    let url = format!("https://{SOLOIST_CDN}/{SOLOIST_ZIP}");
    let mut resp = client
        .get(&url)
        .timeout(Duration::from_secs(180))
        .send()
        .await
        .map_err(|e| format!("Soloist download failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Soloist download HTTP error: {e}"))?;

    if resp.url().scheme() != "https" || resp.url().host_str() != Some(SOLOIST_CDN) {
        return Err("Soloist download redirected off Spotify CDN".into());
    }

    let total = resp.content_length().unwrap_or(0);
    if total > ARCHIVE_LIMIT as u64 {
        return Err("Soloist archive exceeds size limit".into());
    }

    let mut bytes = Vec::new();
    let mut last_ui = Instant::now();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Soloist download stream error: {e}"))?
    {
        if bytes.len().saturating_add(chunk.len()) > ARCHIVE_LIMIT {
            return Err("Soloist archive too large".into());
        }
        bytes.extend_from_slice(&chunk);
        if total > 0 && last_ui.elapsed() >= Duration::from_millis(200) {
            let pct = (bytes.len() as u64 * 100 / total).min(100);
            let _ = ev_tx.send(AudioUiEvent::Status(format!(
                "Downloading Spotify Soloist... {pct}%"
            )));
            last_ui = Instant::now();
        }
    }

    let stage = builds_dir.join(format!("staging-{:016x}", rand::random::<u64>()));
    let stage_clone = stage.clone();
    tokio::task::spawn_blocking(move || extract_soloist_zip(&bytes, &stage_clone))
        .await
        .map_err(|e| format!("Extract join error: {e}"))??;

    let exe_stage = stage.join("soloist.exe");
    let mut ver_cmd = tokio::process::Command::new(&exe_stage);
    ver_cmd.arg("--version").kill_on_drop(true);
    #[cfg(windows)]
    ver_cmd.creation_flags(0x08000000);
    let output = tokio::time::timeout(Duration::from_secs(10), ver_cmd.output())
        .await
        .map_err(|_| "Soloist --version timed out".to_string())?
        .map_err(|e| format!("Soloist --version failed: {e}"))?;

    if !output.status.success() {
        let _ = tokio::fs::remove_dir_all(&stage).await;
        return Err("Downloaded soloist.exe could not run on this PC".into());
    }

    let ver_str = String::from_utf8_lossy(&output.stdout);
    let (version, built) = parse_soloist_version(&ver_str, now_secs());
    let exe_bytes = tokio::fs::read(&exe_stage)
        .await
        .map_err(|e| format!("Read extracted soloist.exe error: {e}"))?;
    let digest = format!("{:x}", Sha256::digest(&exe_bytes));

    let dest = builds_dir.join(&digest);
    if !dest.exists() {
        let mut renamed = false;
        for delay in [50, 150, 400, 1000] {
            if tokio::fs::rename(&stage, &dest).await.is_ok() {
                renamed = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(delay)).await;
        }
        if !renamed {
            let _ = tokio::fs::remove_dir_all(&stage).await;
            return Err("Could not move Soloist build into place".into());
        }
    } else {
        let _ = tokio::fs::remove_dir_all(&stage).await;
    }

    let meta = BuildMeta {
        version,
        built,
        checked: now_secs(),
        digest,
    };
    let meta_bytes = serde_json::to_vec_pretty(&meta).map_err(|e| e.to_string())?;
    tokio::fs::write(builds_dir.join("current.json"), meta_bytes)
        .await
        .map_err(|e| e.to_string())?;
    Ok(meta)
}

fn parse_soloist_version(text: &str, now: u64) -> (String, u64) {
    let words: Vec<_> = text.split_whitespace().collect();
    let version = words.get(1).copied().unwrap_or("latest").to_string();
    let built = words
        .iter()
        .position(|w| *w == "build")
        .and_then(|idx| words.get(idx + 1))
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(now);
    (version, built)
}

fn extract_soloist_zip(bytes: &[u8], dest: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|e| format!("Invalid Soloist zip: {e}"))?;
    if archive.len() > 64 {
        return Err("Too many entries in Soloist archive".into());
    }
    let mut total_written = 0_u64;
    let mut found_exe = false;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if !entry.is_file() || entry.is_symlink() {
            continue;
        }
        let fname = {
            let path = Path::new(entry.name());
            if !path
                .components()
                .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
            {
                return Err("Unsafe path inside Soloist archive".into());
            }
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            name.to_string()
        };
        if !matches!(
            fname.as_str(),
            "soloist.exe" | "THIRD_PARTY_LICENSES.txt" | "CHANGELOG.md"
        ) {
            continue;
        }
        let entry_size = entry.size();
        total_written = total_written.saturating_add(entry_size);
        if total_written > EXPANDED_LIMIT {
            return Err("Soloist archive expanded size exceeded limit".into());
        }
        let out_path = dest.join(&fname);
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&out_path)
            .map_err(|e| e.to_string())?;
        std::io::copy(&mut (&mut entry).take(entry_size + 1), &mut out)
            .map_err(|e| e.to_string())?;
        if fname == "soloist.exe" {
            found_exe = true;
        }
    }
    if !found_exe {
        return Err("soloist.exe missing inside archive".into());
    }
    Ok(())
}

#[cfg(windows)]
fn attach_kill_on_close_job(child: &tokio::process::Child) -> Option<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    let proc_handle = child.raw_handle()?;
    let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if job.is_null() {
        return None;
    }
    let job = unsafe { OwnedHandle::from_raw_handle(job) };
    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    let ok = unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&raw const info).cast(),
            std::mem::size_of_val(&info) as u32,
        )
    };
    if ok == 0 {
        return None;
    }
    if unsafe { AssignProcessToJobObject(job.as_raw_handle(), proc_handle) } == 0 {
        return None;
    }
    Some(job)
}

#[cfg(not(windows))]
fn attach_kill_on_close_job(_child: &tokio::process::Child) -> Option<()> {
    None
}
