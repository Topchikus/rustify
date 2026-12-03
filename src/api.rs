use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use iced::Color;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::model::{
    camelot_from_spotify, smart_order_for_mix, AlbumSummary, ArtistSummary, CatalogSearchResult,
    LyricLine, LyricSyllable, LyricsData, MixTransition, Playlist, ShowSummary, Track,
    TrackMixFeatures, UserProfile,
};

pub const DEFAULT_CLIENT_ID: &str = "";
const REDIRECT_URI: &str = "rustify://callback";
const INTERNAL_IPC_ADDR: &str = "127.0.0.1:48888";
const SCOPES: &str = "user-read-email user-read-private user-follow-read user-follow-modify user-library-read user-library-modify playlist-read-private playlist-read-collaborative user-read-playback-state user-modify-playback-state user-read-recently-played user-top-read streaming";

fn default_language() -> String {
    "ru".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthConfig {
    pub client_id: String,
    #[serde(default)]
    pub proxy_url: String,
    #[serde(default)]
    pub soloist_api_key: String,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default)]
    pub crossfade_secs: u8,
    #[serde(default)]
    pub mix_enabled: HashSet<String>,
    #[serde(default)]
    pub mix_transitions: HashMap<String, MixTransition>,
    #[serde(default)]
    pub last_track: Option<Track>,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub expires_at_unix: Option<u64>,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            client_id: DEFAULT_CLIENT_ID.to_string(),
            proxy_url: String::new(),
            soloist_api_key: String::new(),
            language: default_language(),
            crossfade_secs: 0,
            mix_enabled: HashSet::new(),
            mix_transitions: HashMap::new(),
            last_track: None,
            access_token: None,
            refresh_token: None,
            expires_at_unix: None,
        }
    }
}

impl AuthConfig {
    pub fn config_path() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("rustify").join("config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<Self>(&raw) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, json).map_err(|e| e.to_string())
    }
}

pub fn log_path() -> PathBuf {
    AuthConfig::config_path()
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .join("rustify.log")
}

static LOG_LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();

pub fn init_log() {
    let p = log_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(meta) = std::fs::metadata(&p) {
        if meta.len() > 512 * 1024 {
            let _ = std::fs::write(&p, b"");
        }
    }
    app_log("=== Rustify session started ===");
}

pub fn app_log(msg: &str) {
    use std::io::Write;
    let lock = LOG_LOCK.get_or_init(|| std::sync::Mutex::new(()));
    let _g = lock.lock();
    let p = log_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let secs = now_unix();
    let line = format!("[{secs}] {msg}\n");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = f.write_all(line.as_bytes());
    }
}

static RATE_LIMIT_UNTIL_UNIX: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

pub fn rate_limit_remaining_secs() -> u64 {
    let until = RATE_LIMIT_UNTIL_UNIX.load(std::sync::atomic::Ordering::Relaxed);
    let now = now_unix();
    until.saturating_sub(now)
}

pub fn is_rate_limited() -> bool {
    rate_limit_remaining_secs() > 0
}

pub fn reset_rate_limit() {
    RATE_LIMIT_UNTIL_UNIX.store(0, std::sync::atomic::Ordering::Relaxed);
}

fn format_retry_wait(secs: u64) -> String {
    if secs >= 3600 {
        let hours = secs / 3600;
        let mins = (secs % 3600) / 60;
        if mins > 0 {
            format!("{hours} ч {mins} мин")
        } else {
            format!("{hours} ч")
        }
    } else if secs >= 60 {
        let mins = secs / 60;
        format!("{mins} мин")
    } else {
        format!("{secs} сек")
    }
}

pub fn note_rate_limit(retry_after_secs: u64, context: &str, ra_raw: &str, body_snippet: &str) {
    let clamped = retry_after_secs.clamp(5, 86400);
    let until = now_unix().saturating_add(clamped);
    RATE_LIMIT_UNTIL_UNIX.fetch_max(until, std::sync::atomic::Ordering::Relaxed);
    app_log(&format!(
        "HTTP 429 on {context} (Retry-After={ra_raw:?}, cooldown={clamped}s): {body_snippet}"
    ));
}

pub fn build_http_client(proxy_url: &str) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .user_agent(concat!("Rustify/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(8))
        .timeout(std::time::Duration::from_secs(12));
    let trimmed = proxy_url.trim();
    if !trimmed.is_empty() {
        let proxy = reqwest::Proxy::all(trimmed).map_err(|e| format!("Invalid proxy URL: {e}"))?;
        builder = builder.proxy(proxy);
    }
    builder.build().map_err(|e| e.to_string())
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
}

#[derive(Deserialize)]
struct ApiErrorEnvelope {
    error: Option<ApiErrorBody>,
}

#[derive(Deserialize)]
struct ApiErrorBody {
    message: Option<String>,
}

fn format_api_error(prefix: &str, status: reqwest::StatusCode, body: &str) -> String {
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        let rem = rate_limit_remaining_secs();
        if rem > 0 {
            return format!(
                "Spotify API вернул 429 (лимит запросов, Retry-After {rem} сек). Подробности в rustify.log."
            );
        }
        return "Spotify временно ограничил число запросов (429 Too Many Requests). Подождите 1–2 минуты и повторите.".to_string();
    }
    if let Ok(env) = serde_json::from_str::<ApiErrorEnvelope>(body) {
        if let Some(msg) = env.error.and_then(|e| e.message) {
            return format!("{prefix} ({status}): {msg}");
        }
    }
    if body.trim().is_empty() {
        format!("{prefix}: HTTP {status}")
    } else {
        format!("{prefix} ({status}): {body}")
    }
}

async fn spotify_get(
    http: &reqwest::Client,
    url: &str,
    token: &str,
) -> Result<reqwest::Response, String> {
    let short_url = url.split('?').next().unwrap_or(url);
    let rem = rate_limit_remaining_secs();
    if rem > 0 {
        app_log(&format!("HTTP skipped {short_url} (429 cooldown {rem}s)"));
        return Err(format!(
            "Spotify API вернул 429 (лимит запросов, осталось {rem} сек). Подробности в rustify.log."
        ));
    }
    let mut attempt = 0_u8;
    loop {
        let res = http
            .get(url)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| {
                app_log(&format!("HTTP GET ERR {short_url}: {e}"));
                e.to_string()
            })?;
        let status = res.status();
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            let ra_raw = res
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .trim()
                .to_string();
            let ra_parsed = ra_raw.parse::<u64>().ok();
            let body_txt = res.text().await.unwrap_or_default();
            let snippet: String = body_txt.replace(['\r', '\n'], " ").chars().take(180).collect();

            // Only retry inline if Spotify explicitly asked for a short wait (<= 5s) on first attempt
            if attempt == 0 && ra_parsed.is_some_and(|s| (1..=5).contains(&s)) {
                let wait_secs = ra_parsed.unwrap_or(2);
                app_log(&format!(
                    "HTTP 429 on {short_url} (Retry-After={ra_raw:?}, waiting {wait_secs}s): {snippet}"
                ));
                tokio::time::sleep(std::time::Duration::from_secs(wait_secs)).await;
                attempt += 1;
                continue;
            }

            let cooldown = ra_parsed.unwrap_or(30);
            note_rate_limit(cooldown, short_url, &ra_raw, &snippet);
            let wait_human = format_retry_wait(cooldown);
            if body_txt.contains("QUOTA_EXCEEDED") || cooldown >= 600 {
                return Err(format!(
                    "Spotify API вернул 429 QUOTA_EXCEEDED (ожидание {wait_human}): лимит для этого Client ID временно исчерпан. Подождите или укажите свой Spotify Client ID в Настройках."
                ));
            }
            return Err(format!(
                "Spotify API вернул 429 (повтор через {wait_human}). Подробности в rustify.log."
            ));
        }
        if !status.is_success() {
            app_log(&format!("HTTP {status} on {short_url}"));
        }
        return Ok(res);
    }
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn generate_pkce_pair() -> (String, String) {
    let mut bytes = [0u8; 64];
    rand::thread_rng().fill_bytes(&mut bytes);
    let verifier = URL_SAFE_NO_PAD.encode(bytes);
    let digest = Sha256::digest(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(digest);
    (verifier, challenge)
}

static LOGIN_CANCEL_TX: std::sync::OnceLock<std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>> =
    std::sync::OnceLock::new();

pub fn register_url_protocol() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let exe_str = exe.to_string_lossy().into_owned();
        let icon_val = format!("\"{exe_str}\",0");
        let cmd_val = format!("\"{exe_str}\" \"%1\"");

        let commands: [&[&str]; 4] = [
            &["add", r"HKCU\Software\Classes\rustify", "/ve", "/d", "URL:Rustify Protocol", "/f"],
            &["add", r"HKCU\Software\Classes\rustify", "/v", "URL Protocol", "/d", "", "/f"],
            &["add", r"HKCU\Software\Classes\rustify\DefaultIcon", "/ve", "/d", &icon_val, "/f"],
            &["add", r"HKCU\Software\Classes\rustify\shell\open\command", "/ve", "/d", &cmd_val, "/f"],
        ];
        for args in commands {
            let _ = std::process::Command::new("reg")
                .args(args)
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        }
    }
}

fn ipc_port_path() -> PathBuf {
    AuthConfig::config_path()
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .join("ipc.port")
}

struct IpcPortGuard(PathBuf);
impl Drop for IpcPortGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn forward_deep_link_to_running_app(uri: &str) -> bool {
    use std::io::{Read, Write};
    let port: u16 = std::fs::read_to_string(ipc_port_path())
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(48888);
    let addr = format!("127.0.0.1:{port}");
    let Ok(mut stream) = std::net::TcpStream::connect(&addr) else {
        app_log(&format!("ipc forward: connect failed to {addr}"));
        return false;
    };
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
    let line = format!("{}\n", uri.trim());
    if stream.write_all(line.as_bytes()).is_err() || stream.flush().is_err() {
        app_log(&format!("ipc forward: write failed to {addr}"));
        return false;
    }
    let mut ack = [0u8; 8];
    let _ = stream.read(&mut ack);
    app_log(&format!("ipc forward: delivered to {addr}"));
    true
}

pub fn cancel_pending_login() {
    let lock = LOGIN_CANCEL_TX.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(mut guard) = lock.lock() {
        if let Some(tx) = guard.take() {
            let _ = tx.send(());
        }
    }
}

pub fn new_pkce_pair() -> (String, String) {
    generate_pkce_pair()
}

pub fn extract_code_from_callback(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(u) = url::Url::parse(trimmed) {
        if let Some(c) = u.query_pairs().find(|(k, _)| k == "code").map(|(_, v)| v.into_owned()) {
            return Some(c);
        }
    }
    if let Some(rest) = trimmed.split("code=").nth(1) {
        let code = rest.split('&').next().unwrap_or("").trim();
        if !code.is_empty() {
            return Some(code.to_string());
        }
    }
    if !trimmed.contains("://") && !trimmed.contains(' ') && trimmed.len() > 20 {
        return Some(trimmed.to_string());
    }
    None
}

#[allow(dead_code)]
pub async fn run_pkce_browser_flow(
    client_id: &str,
    redirect_uri: &str,
    bind_addr: &str,
    scopes: &str,
    proxy_url: &str,
    success_title: &str,
) -> Result<(String, Option<String>, u64), String> {
    let (verifier, challenge) = generate_pkce_pair();
    run_pkce_browser_flow_with_pair(
        client_id,
        redirect_uri,
        bind_addr,
        scopes,
        proxy_url,
        success_title,
        verifier,
        challenge,
    )
    .await
}

pub async fn run_pkce_browser_flow_with_pair(
    client_id: &str,
    redirect_uri: &str,
    _bind_addr: &str,
    scopes: &str,
    proxy_url: &str,
    success_title: &str,
    verifier: String,
    challenge: String,
) -> Result<(String, Option<String>, u64), String> {
    cancel_pending_login();
    tokio::time::sleep(std::time::Duration::from_millis(60)).await;
    register_url_protocol();

    let listener = TcpListener::bind("127.0.0.1:0").await.map_err(|e| {
        format!("Не удалось открыть локальный сокет для входа: {e}")
    })?;
    let port = listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .port();
    let ipc_file = ipc_port_path();
    if let Some(parent) = ipc_file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&ipc_file, port.to_string());
    let _port_guard = IpcPortGuard(ipc_file);
    app_log(&format!("oauth: listening ipc 127.0.0.1:{port}"));

    let (cancel_tx, mut cancel_rx) = tokio::sync::oneshot::channel::<()>();
    {
        let lock = LOGIN_CANCEL_TX.get_or_init(|| std::sync::Mutex::new(None));
        if let Ok(mut guard) = lock.lock() {
            *guard = Some(cancel_tx);
        }
    }

    let mut auth_url =
        url::Url::parse("https://accounts.spotify.com/authorize").map_err(|e| e.to_string())?;
    auth_url
        .query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("code_challenge_method", "S256")
        .append_pair("code_challenge", &challenge)
        .append_pair("scope", scopes);

    open::that_detached(auth_url.as_str())
        .map_err(|e| format!("Не удалось открыть браузер: {e}"))?;

    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(180);
    let code: String = loop {
        let accepted = tokio::select! {
            _ = &mut cancel_rx => {
                return Err("Авторизация отменена.".into());
            }
            _ = tokio::time::sleep_until(deadline) => {
                return Err("Время ожидания браузера истекло. Нажмите «Открыть приложение Rustify» в браузере или вставьте ссылку возврата ниже.".into());
            }
            res = listener.accept() => res,
        };

        let (mut socket, _) = accepted.map_err(|e| format!("Callback accept error: {e}"))?;
        let mut req_bytes = Vec::with_capacity(2048);
        let mut buf = [0u8; 2048];
        while req_bytes.len() < 16384 {
            match tokio::time::timeout(std::time::Duration::from_millis(900), socket.read(&mut buf)).await {
                Ok(Ok(0)) | Err(_) => break,
                Ok(Ok(n)) => {
                    req_bytes.extend_from_slice(&buf[..n]);
                    if req_bytes.ends_with(b"\n") || req_bytes.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                Ok(Err(_)) => break,
            }
        }
        if req_bytes.is_empty() {
            continue;
        }

        let request = String::from_utf8_lossy(&req_bytes);
        let trimmed = request.trim();

        // Case 1: Forwarded directly by secondary instance launched via rustify://callback?...
        if trimmed.to_ascii_lowercase().starts_with("rustify://") {
            app_log("oauth: received rustify:// deep-link payload");
            let parsed_url = url::Url::parse(trimmed).ok();
            if let Some(err) = parsed_url
                .as_ref()
                .and_then(|u| u.query_pairs().find(|(k, _)| k == "error").map(|(_, v)| v.into_owned()))
            {
                app_log(&format!("oauth: spotify returned error={err}"));
                return Err(format!("Spotify отклонил вход: {err}"));
            }
            if let Some(c) = extract_code_from_callback(trimmed) {
                app_log(&format!("oauth: code extracted (len={})", c.len()));
                let _ = socket.write_all(b"OK\n").await;
                let _ = socket.flush().await;
                let _ = socket.shutdown().await;
                break c;
            }
            continue;
        }

        // Case 2: HTTP fallback if ever hit directly via browser
        let first_line = request.lines().next().unwrap_or("");
        let path_part = first_line.split_whitespace().nth(1).unwrap_or("/");
        if !path_part.starts_with("/callback") {
            let _ = socket
                .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await;
            let _ = socket.shutdown().await;
            continue;
        }

        let parsed = url::Url::parse(&format!("http://{INTERNAL_IPC_ADDR}{path_part}"))
            .map_err(|e| e.to_string())?;
        if let Some(err) = parsed
            .query_pairs()
            .find(|(k, _)| k == "error")
            .map(|(_, v)| v.into_owned())
        {
            return Err(format!("Spotify отклонил вход: {err}"));
        }

        if let Some(c) = parsed
            .query_pairs()
            .find(|(k, _)| k == "code")
            .map(|(_, v)| v.to_string())
        {
            let body = format!(
                "<html><body style='background:#121212;color:#fff;font-family:sans-serif;text-align:center;padding-top:60px'>\
                 <h2 style='color:#1ed760'>{success_title}</h2>\
                 <p>You can close this tab and return to Rustify.</p></body></html>"
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = socket.write_all(resp.as_bytes()).await;
            let _ = socket.flush().await;
            let _ = socket.shutdown().await;
            break c;
        }
    };

    drop(listener);
    exchange_pkce_raw(client_id, &code, &verifier, redirect_uri, proxy_url).await
}

async fn exchange_pkce_raw(
    client_id: &str,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
    proxy_url: &str,
) -> Result<(String, Option<String>, u64), String> {
    app_log("oauth: exchanging code at /api/token");
    let http = build_http_client(proxy_url)?;
    let res = http
        .post("https://accounts.spotify.com/api/token")
        .form(&[
            ("client_id", client_id),
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("code_verifier", verifier),
        ])
        .send()
        .await
        .map_err(|e| {
            app_log(&format!("oauth: token request error: {e}"));
            format!("Не удалось связаться с Spotify Token API (проверьте VPN/прокси): {e}")
        })?;

    if !res.status().is_success() {
        let status = res.status();
        let txt = res.text().await.unwrap_or_default();
        app_log(&format!("oauth: token HTTP {status}"));
        return Err(format_api_error("Token exchange failed", status, &txt));
    }

    let tok: TokenResponse = res.json().await.map_err(|e| e.to_string())?;
    app_log("oauth: token exchange succeeded");
    Ok((tok.access_token, tok.refresh_token, tok.expires_in))
}

pub async fn login_pkce_with_pair(
    client_id: String,
    proxy_url: String,
    verifier: String,
    challenge: String,
) -> Result<AuthConfig, String> {
    let client_id = client_id.trim().to_string();
    if client_id.is_empty() {
        return Err("Client ID is empty".into());
    }

    let (access_token, refresh_token, expires_in) = run_pkce_browser_flow_with_pair(
        &client_id,
        REDIRECT_URI,
        "127.0.0.1:8888",
        SCOPES,
        &proxy_url,
        "Rustify connected!",
        verifier,
        challenge,
    )
    .await?;

    save_pkce_config(client_id, proxy_url, access_token, refresh_token, expires_in)
}

pub async fn exchange_pkce_code(
    client_id: String,
    code: String,
    verifier: String,
    proxy_url: String,
) -> Result<AuthConfig, String> {
    cancel_pending_login();
    let client_id = client_id.trim().to_string();
    if client_id.is_empty() {
        return Err("Client ID is empty".into());
    }
    let (access_token, refresh_token, expires_in) =
        exchange_pkce_raw(&client_id, code.trim(), &verifier, REDIRECT_URI, &proxy_url).await?;
    save_pkce_config(client_id, proxy_url, access_token, refresh_token, expires_in)
}

fn save_pkce_config(
    client_id: String,
    proxy_url: String,
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
) -> Result<AuthConfig, String> {
    let existing = AuthConfig::load();
    let cfg = AuthConfig {
        client_id,
        proxy_url: proxy_url.trim().to_string(),
        soloist_api_key: existing.soloist_api_key,
        language: existing.language,
        crossfade_secs: existing.crossfade_secs,
        mix_enabled: existing.mix_enabled,
        mix_transitions: existing.mix_transitions,
        last_track: existing.last_track,
        access_token: Some(access_token),
        refresh_token,
        expires_at_unix: Some(now_unix() + expires_in),
    };
    cfg.save()?;
    Ok(cfg)
}

#[allow(dead_code)]
pub async fn login_pkce(client_id: String, proxy_url: String) -> Result<AuthConfig, String> {
    let (v, c) = generate_pkce_pair();
    login_pkce_with_pair(client_id, proxy_url, v, c).await
}

pub async fn ensure_valid_token(mut cfg: AuthConfig) -> Result<AuthConfig, String> {
    let expired = cfg
        .expires_at_unix
        .map(|exp| now_unix() + 60 >= exp)
        .unwrap_or(true);

    if !expired && cfg.access_token.is_some() {
        return Ok(cfg);
    }

    let refresh = cfg
        .refresh_token
        .clone()
        .ok_or_else(|| "No refresh token; please sign in again".to_string())?;

    let http = build_http_client(&cfg.proxy_url)?;
    let res = http
        .post("https://accounts.spotify.com/api/token")
        .form(&[
            ("client_id", cfg.client_id.as_str()),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh.as_str()),
        ])
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if !res.status().is_success() {
        let status = res.status();
        let txt = res.text().await.unwrap_or_default();
        return Err(format_api_error("Token refresh failed", status, &txt));
    }

    let tok: TokenResponse = res.json().await.map_err(|e| e.to_string())?;
    cfg.access_token = Some(tok.access_token);
    if tok.refresh_token.is_some() {
        cfg.refresh_token = tok.refresh_token;
    }
    cfg.expires_at_unix = Some(now_unix() + tok.expires_in);
    cfg.save()?;
    Ok(cfg)
}

#[derive(Deserialize)]
struct ApiImage {
    url: String,
    #[serde(default)]
    width: Option<u32>,
}

#[derive(Deserialize)]
struct ApiMe {
    display_name: Option<String>,
    #[serde(default)]
    images: Vec<ApiImage>,
}

#[derive(Deserialize)]
struct PlaylistsPage {
    items: Vec<ApiPlaylist>,
}

#[derive(Deserialize)]
struct ApiPlaylist {
    id: String,
    name: String,
    description: Option<String>,
    owner: ApiOwner,
    #[serde(default)]
    images: Vec<ApiImage>,
}

#[derive(Deserialize)]
struct ApiOwner {
    display_name: Option<String>,
}

#[derive(Deserialize)]
struct PlaylistTracksPage {
    items: Vec<PlaylistTrackItem>,
}

#[derive(Deserialize)]
struct PlaylistTrackItem {
    #[serde(default)]
    track: Option<ApiTrack>,
    #[serde(default)]
    item: Option<ApiTrack>,
}

#[derive(Deserialize)]
struct SavedTracksPage {
    items: Vec<SavedTrackItem>,
}

#[derive(Deserialize)]
struct SavedTrackItem {
    track: ApiTrack,
}

#[derive(Deserialize)]
struct FollowedArtistsResponse {
    artists: FollowedArtistsPage,
}

#[derive(Deserialize)]
struct FollowedArtistsPage {
    items: Vec<ApiArtistFull>,
}

#[derive(Deserialize)]
struct SavedAlbumsPage {
    items: Vec<SavedAlbumItem>,
}

#[derive(Deserialize)]
struct SavedAlbumItem {
    album: ApiAlbumFull,
}

#[derive(Deserialize)]
struct RecentlyPlayedPage {
    items: Vec<RecentItem>,
}

#[derive(Deserialize)]
struct RecentItem {
    track: ApiTrack,
}

#[derive(Deserialize)]
struct TopTracksPage {
    items: Vec<ApiTrack>,
}

#[derive(Deserialize)]
struct TopArtistsPage {
    items: Vec<ApiArtistFull>,
}

#[derive(Deserialize)]
struct ApiFollowers {
    total: Option<u64>,
}

#[derive(Deserialize)]
struct ApiArtistFull {
    id: String,
    name: String,
    #[serde(default)]
    images: Vec<ApiImage>,
    followers: Option<ApiFollowers>,
    #[serde(default)]
    genres: Vec<String>,
}

#[derive(Deserialize)]
struct ApiTrack {
    id: Option<String>,
    name: String,
    duration_ms: u32,
    artists: Vec<ApiArtistRef>,
    album: ApiAlbumRef,
}

#[derive(Deserialize)]
struct ApiArtistRef {
    id: Option<String>,
    name: String,
}

#[derive(Deserialize)]
struct ApiAlbumRef {
    id: Option<String>,
    name: String,
    #[serde(default)]
    images: Vec<ApiImage>,
}

#[derive(Deserialize)]
struct ApiAlbumPage {
    items: Vec<Option<ApiAlbumFull>>,
}

#[derive(Deserialize)]
struct ApiAlbumFull {
    id: String,
    name: String,
    #[serde(default)]
    release_date: String,
    #[serde(default)]
    artists: Vec<ApiArtistRef>,
    #[serde(default)]
    images: Vec<ApiImage>,
}

#[derive(Deserialize)]
struct ApiAlbumDetail {
    id: String,
    name: String,
    #[serde(default)]
    release_date: String,
    #[serde(default)]
    artists: Vec<ApiArtistRef>,
    #[serde(default)]
    images: Vec<ApiImage>,
    tracks: ApiAlbumTracksPage,
}

#[derive(Deserialize)]
struct ApiAlbumTracksPage {
    items: Vec<ApiSimpleTrack>,
}

#[derive(Deserialize)]
struct ApiSimpleTrack {
    id: Option<String>,
    name: String,
    duration_ms: u32,
    #[serde(default)]
    artists: Vec<ApiArtistRef>,
}

#[derive(Deserialize)]
struct SearchApiResponse {
    tracks: Option<SearchTracksPage>,
    artists: Option<SearchArtistsPage>,
    albums: Option<ApiAlbumPage>,
    playlists: Option<SearchPlaylistsPage>,
    shows: Option<SearchShowsPage>,
}

#[derive(Deserialize)]
struct SearchTracksPage {
    items: Vec<Option<ApiTrack>>,
}

#[derive(Deserialize)]
struct SearchArtistsPage {
    items: Vec<Option<ApiArtistFull>>,
}

#[derive(Deserialize)]
struct SearchPlaylistsPage {
    items: Vec<Option<ApiPlaylist>>,
}

#[derive(Deserialize)]
struct SearchShowsPage {
    items: Vec<Option<ApiShow>>,
}

#[derive(Deserialize)]
struct SavedShowsPage {
    items: Vec<SavedShowItem>,
}

#[derive(Deserialize)]
struct SavedShowItem {
    show: ApiShow,
}

#[derive(Deserialize)]
struct ApiShow {
    id: String,
    name: String,
    #[serde(default)]
    publisher: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    images: Vec<ApiImage>,
    #[serde(default)]
    external_urls: Option<ApiExternalUrls>,
}

#[derive(Deserialize)]
struct ApiExternalUrls {
    #[serde(default)]
    spotify: Option<String>,
}

pub fn upgrade_cover_url(url: String) -> String {
    url.replace("ab67616d00004851", "ab67616d0000b273")
        .replace("ab67616d00001e02", "ab67616d0000b273")
}

fn pick_image(images: &[ApiImage]) -> Option<String> {
    if images.is_empty() {
        return None;
    }
    images
        .iter()
        .max_by_key(|i| i.width.unwrap_or(640))
        .or_else(|| images.first())
        .map(|i| upgrade_cover_url(i.url.clone()))
}

fn map_track(t: ApiTrack, liked: bool) -> Track {
    let first_artist_id = t.artists.first().and_then(|a| a.id.clone());
    let artist = t
        .artists
        .into_iter()
        .map(|a| a.name)
        .collect::<Vec<_>>()
        .join(", ");
    let cover_url = pick_image(&t.album.images);
    Track {
        id: t.id.unwrap_or_default(),
        title: t.name,
        artist,
        artist_id: first_artist_id,
        album: t.album.name,
        album_id: t.album.id,
        duration_secs: t.duration_ms / 1000,
        liked,
        cover_url,
    }
}

fn map_artist(a: ApiArtistFull) -> ArtistSummary {
    ArtistSummary {
        id: a.id,
        name: a.name,
        image_url: pick_image(&a.images),
        followers: a.followers.and_then(|f| f.total).unwrap_or(0),
        genres: a.genres,
    }
}

fn map_album(al: ApiAlbumFull) -> AlbumSummary {
    let artist = al
        .artists
        .into_iter()
        .map(|a| a.name)
        .collect::<Vec<_>>()
        .join(", ");
    AlbumSummary {
        id: al.id,
        name: al.name,
        artist,
        release_year: al.release_date.chars().take(4).collect(),
        image_url: pick_image(&al.images),
        accent: Color::from_rgb(56.0 / 255.0, 56.0 / 255.0, 66.0 / 255.0),
        tracks: Vec::new(),
    }
}

pub async fn fetch_user_profile(token: &str, proxy_url: &str) -> Result<UserProfile, String> {
    let http = build_http_client(proxy_url)?;
    let res = spotify_get(&http, "https://api.spotify.com/v1/me", token).await?;

    if !res.status().is_success() {
        let status = res.status();
        let txt = res.text().await.unwrap_or_default();
        return Err(format_api_error("Profile error", status, &txt));
    }
    let me: ApiMe = res.json().await.map_err(|e| e.to_string())?;
    Ok(UserProfile {
        display_name: me.display_name.unwrap_or_else(|| "Spotify User".into()),
        avatar_url: me.images.first().map(|i| i.url.clone()),
    })
}

pub async fn fetch_library(token: &str, proxy_url: &str) -> Result<Vec<Playlist>, String> {
    let http = build_http_client(proxy_url)?;
    let mut result = Vec::new();

    // 1. User playlists first (1 lightweight call)
    let pl_res = spotify_get(
        &http,
        "https://api.spotify.com/v1/me/playlists?limit=50",
        token,
    )
    .await;

    let mut playlists = Vec::new();
    let mut pl_err: Option<String> = None;
    match pl_res {
        Ok(resp) if resp.status().is_success() => {
            let page: PlaylistsPage = resp.json().await.map_err(|e| e.to_string())?;
            for pl in page.items {
                playlists.push(Playlist {
                    id: pl.id,
                    name: pl.name,
                    owner: pl.owner.display_name.unwrap_or_else(|| "Spotify".into()),
                    description: pl.description.unwrap_or_default(),
                    image_url: pick_image(&pl.images),
                    accent: Color::from_rgb(40.0 / 255.0, 62.0 / 255.0, 74.0 / 255.0),
                    tracks: Vec::new(),
                });
            }
        }
        Ok(resp) => {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            pl_err = Some(format_api_error("Library error", status, &txt));
        }
        Err(e) => {
            pl_err = Some(e);
        }
    }

    // 2. Liked Songs (single page = 50 tracks at login to respect Spotify rate limits)
    let mut liked_tracks = Vec::new();
    let mut tracks_err: Option<String> = None;
    if !is_rate_limited() {
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        match spotify_get(&http, "https://api.spotify.com/v1/me/tracks?limit=50", token).await {
            Ok(saved_res) if saved_res.status().is_success() => {
                let saved: SavedTracksPage = saved_res.json().await.map_err(|e| e.to_string())?;
                liked_tracks.extend(saved.items.into_iter().map(|i| map_track(i.track, true)));
            }
            Ok(saved_res) => {
                let status = saved_res.status();
                let txt = saved_res.text().await.unwrap_or_default();
                tracks_err = Some(format_api_error("Library error", status, &txt));
            }
            Err(e) => {
                tracks_err = Some(e);
            }
        }
    }

    if playlists.is_empty() && liked_tracks.is_empty() {
        if let Some(err) = tracks_err.or(pl_err) {
            return Err(err);
        }
    }

    result.push(Playlist {
        id: "liked".into(),
        name: "Любимые треки".into(),
        owner: "Вы".into(),
        description: "Ваши любимые треки в Spotify".into(),
        image_url: None,
        accent: Color::from_rgb(80.0 / 255.0, 56.0 / 255.0, 160.0 / 255.0),
        tracks: liked_tracks,
    });
    result.extend(playlists);

    Ok(result)
}

pub async fn fetch_followed_artists(
    token: &str,
    proxy_url: &str,
) -> (Vec<ArtistSummary>, bool) {
    let Ok(http) = build_http_client(proxy_url) else {
        return (Vec::new(), false);
    };
    let Ok(res) = spotify_get(
        &http,
        "https://api.spotify.com/v1/me/following?type=artist&limit=50",
        token,
    )
    .await
    else {
        return (Vec::new(), false);
    };
    if res.status() == reqwest::StatusCode::FORBIDDEN {
        return (Vec::new(), true);
    }
    if !res.status().is_success() {
        return (Vec::new(), false);
    }
    let Ok(parsed) = res.json::<FollowedArtistsResponse>().await else {
        return (Vec::new(), false);
    };
    (
        parsed.artists.items.into_iter().map(map_artist).collect(),
        false,
    )
}

pub async fn fetch_saved_albums(token: &str, proxy_url: &str) -> Vec<AlbumSummary> {
    let Ok(http) = build_http_client(proxy_url) else {
        return Vec::new();
    };
    let Ok(res) = spotify_get(&http, "https://api.spotify.com/v1/me/albums?limit=50", token).await
    else {
        return Vec::new();
    };
    if !res.status().is_success() {
        return Vec::new();
    }
    let Ok(parsed) = res.json::<SavedAlbumsPage>().await else {
        return Vec::new();
    };
    parsed.items.into_iter().map(|i| map_album(i.album)).collect()
}

fn pick_distinct_cover(tracks: &[Track], used: &mut Vec<String>) -> Option<String> {
    if let Some(url) = tracks
        .iter()
        .filter_map(|t| t.cover_url.as_ref())
        .find(|u| !used.contains(u))
    {
        used.push(url.clone());
        return Some(url.clone());
    }
    tracks.first().and_then(|t| t.cover_url.clone())
}

fn build_artist_summary(tracks: &[Track]) -> String {
    let mut names = Vec::new();
    for t in tracks {
        let first = t.artist.split(',').next().unwrap_or("").trim().to_string();
        if !first.is_empty() && !names.contains(&first) {
            names.push(first);
            if names.len() >= 3 {
                break;
            }
        }
    }
    if names.is_empty() {
        "Подобрано для вас".into()
    } else {
        format!("{} и др.", names.join(", "))
    }
}

pub async fn fetch_top_artists(token: &str, proxy_url: &str) -> Result<Vec<ArtistSummary>, String> {
    let http = build_http_client(proxy_url)?;
    let res = spotify_get(
        &http,
        "https://api.spotify.com/v1/me/top/artists?limit=15",
        token,
    )
    .await?;
    if !res.status().is_success() {
        return Ok(Vec::new());
    }
    let page: TopArtistsPage = res.json().await.map_err(|e| e.to_string())?;
    Ok(page.items.into_iter().map(map_artist).collect())
}

async fn search_artist_tracks(
    http: &reqwest::Client,
    token: &str,
    artist_name: &str,
    liked_ids: &HashSet<String>,
) -> Vec<Track> {
    let Ok(mut url) = url::Url::parse("https://api.spotify.com/v1/search") else {
        return Vec::new();
    };
    let q = format!("artist:\"{artist_name}\"");
    url.query_pairs_mut()
        .append_pair("q", &q)
        .append_pair("type", "track")
        .append_pair("limit", "10");
    let Ok(res) = spotify_get(http, url.as_str(), token).await else {
        return Vec::new();
    };
    if !res.status().is_success() {
        return Vec::new();
    }
    let Ok(parsed) = res.json::<SearchApiResponse>().await else {
        return Vec::new();
    };
    parsed
        .tracks
        .map(|p| {
            p.items
                .into_iter()
                .flatten()
                .map(|t| {
                    let is_l = t
                        .id
                        .as_ref()
                        .map(|tid| liked_ids.contains(tid))
                        .unwrap_or(false);
                    map_track(t, is_l)
                })
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Debug, Clone, Default)]
pub struct PersonalizedHomeContent {
    pub daily_mixes: Vec<Playlist>,
    pub recommended_stations: Vec<Playlist>,
    pub featured_playlists: Vec<Playlist>,
    pub top_2026: Option<Playlist>,
    pub shows: Vec<ShowSummary>,
}

async fn search_tracks_by_query(
    http: &reqwest::Client,
    token: &str,
    query: &str,
    liked_ids: &HashSet<String>,
) -> Vec<Track> {
    if is_rate_limited() || query.trim().is_empty() {
        return Vec::new();
    }
    let Ok(mut url) = url::Url::parse("https://api.spotify.com/v1/search") else {
        return Vec::new();
    };
    url.query_pairs_mut()
        .append_pair("q", query)
        .append_pair("type", "track")
        .append_pair("limit", "10");
    let Ok(res) = spotify_get(http, url.as_str(), token).await else {
        return Vec::new();
    };
    if !res.status().is_success() {
        return Vec::new();
    }
    let Ok(parsed) = res.json::<SearchApiResponse>().await else {
        return Vec::new();
    };
    parsed
        .tracks
        .map(|p| {
            p.items
                .into_iter()
                .flatten()
                .map(|t| {
                    let is_l = t
                        .id
                        .as_ref()
                        .map(|tid| liked_ids.contains(tid))
                        .unwrap_or(false);
                    map_track(t, is_l)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn map_show(s: ApiShow) -> ShowSummary {
    ShowSummary {
        id: s.id,
        name: s.name,
        publisher: if s.publisher.trim().is_empty() {
            "Подкаст Spotify".into()
        } else {
            s.publisher
        },
        description: s.description,
        image_url: pick_image(&s.images),
        external_url: s.external_urls.and_then(|u| u.spotify),
    }
}

fn track_dedup_key(tr: &Track) -> String {
    let title = tr.title.trim().to_lowercase();
    let primary_artist = tr
        .artist
        .split(',')
        .next()
        .unwrap_or("")
        .trim()
        .to_lowercase();
    format!("{title}||{primary_artist}")
}

fn push_unique_track(list: &mut Vec<Track>, seen_keys: &mut HashSet<String>, tr: &Track) -> bool {
    if tr.id.trim().is_empty() {
        return false;
    }
    let title_key = track_dedup_key(tr);
    if !seen_keys.insert(format!("id:{}", tr.id)) || !seen_keys.insert(format!("tk:{title_key}")) {
        return false;
    }
    list.push(tr.clone());
    true
}

/// Builds personalized Made-For-You mixes, Top Tracks 2026, Recommended Stations,
/// server-fetched popular playlists, and podcasts from Spotify Web API.
pub async fn build_personalized_home(
    token: &str,
    proxy_url: &str,
    liked_tracks: &[Track],
    recent_tracks: &[Track],
    seed_artists: &[ArtistSummary],
    user_playlists: &[Playlist],
) -> PersonalizedHomeContent {
    let Ok(http) = build_http_client(proxy_url) else {
        return PersonalizedHomeContent::default();
    };
    let liked_ids: HashSet<String> = liked_tracks.iter().map(|t| t.id.clone()).collect();

    // Stagger top-track requests gently so Spotify never hits 429 burst limits at login
    let short_res = spotify_get(
        &http,
        "https://api.spotify.com/v1/me/top/tracks?time_range=short_term&limit=35",
        token,
    )
    .await;
    let med_res = if !is_rate_limited() {
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        spotify_get(
            &http,
            "https://api.spotify.com/v1/me/top/tracks?time_range=medium_term&limit=40",
            token,
        )
        .await
    } else {
        Err("rate limited".into())
    };
    let long_res = if !is_rate_limited() {
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        spotify_get(
            &http,
            "https://api.spotify.com/v1/me/top/tracks?time_range=long_term&limit=40",
            token,
        )
        .await
    } else {
        Err("rate limited".into())
    };

    let parse_top = |resp: Option<TopTracksPage>| -> Vec<Track> {
        resp.map(|p| {
            p.items
                .into_iter()
                .map(|t| {
                    let is_l = t.id.as_ref().map(|tid| liked_ids.contains(tid)).unwrap_or(false);
                    map_track(t, is_l)
                })
                .collect()
        })
        .unwrap_or_default()
    };

    let short_top = parse_top(match short_res {
        Ok(r) if r.status().is_success() => r.json::<TopTracksPage>().await.ok(),
        _ => None,
    });
    let med_top = parse_top(match med_res {
        Ok(r) if r.status().is_success() => r.json::<TopTracksPage>().await.ok(),
        _ => None,
    });
    let long_top = parse_top(match long_res {
        Ok(r) if r.status().is_success() => r.json::<TopTracksPage>().await.ok(),
        _ => None,
    });

    let mut unique_artist_names: Vec<String> = Vec::new();
    // Interleave recent rotation artists, top artists, and short-term hits so Daily Mixes feel current
    for tr in recent_tracks.iter().chain(short_top.iter()) {
        let primary = tr.artist.split(',').next().unwrap_or("").trim().to_string();
        if !primary.is_empty() && !unique_artist_names.contains(&primary) {
            unique_artist_names.push(primary);
        }
        if unique_artist_names.len() >= 3 {
            break;
        }
    }
    for ar in seed_artists {
        if !ar.name.is_empty() && !unique_artist_names.contains(&ar.name) {
            unique_artist_names.push(ar.name.clone());
        }
        if unique_artist_names.len() >= 8 {
            break;
        }
    }
    for tr in long_top.iter().chain(liked_tracks.iter()) {
        let primary = tr.artist.split(',').next().unwrap_or("").trim().to_string();
        if !primary.is_empty() && !unique_artist_names.contains(&primary) {
            unique_artist_names.push(primary);
        }
        if unique_artist_names.len() >= 8 {
            break;
        }
    }

    // Fetch up to 3 server artist track pools (shared across Daily Mixes, Discover Weekly, and Stations)
    let mut artist_pools: Vec<Vec<Track>> = Vec::new();
    for name in unique_artist_names.iter().take(3) {
        if is_rate_limited() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(130)).await;
        artist_pools.push(search_artist_tracks(&http, token, name, &liked_ids).await);
    }

    let mut mixes = Vec::new();
    let mut used_covers = Vec::new();

    // Combine user history into a deduplicated pool
    let mut user_pool: Vec<Track> = Vec::new();
    let mut seen_pool = HashSet::new();
    for tr in recent_tracks
        .iter()
        .chain(short_top.iter())
        .chain(med_top.iter())
        .chain(long_top.iter())
        .chain(liked_tracks.iter())
    {
        push_unique_track(&mut user_pool, &mut seen_pool, tr);
    }

    // 0. "Твои топ-треки 2026" (Итоги года с сервера Spotify)
    let saved_wrapped = user_playlists.iter().find(|p| {
        let n = p.name.to_lowercase();
        (n.contains("2026") && (n.contains("top") || n.contains("топ") || n.contains("итог")))
            || n.contains("your top songs 2026")
    });
    let mut top_2026_tracks: Vec<Track> = Vec::new();
    let mut seen_2026 = HashSet::new();
    if let Some(pl) = saved_wrapped {
        for tr in &pl.tracks {
            push_unique_track(&mut top_2026_tracks, &mut seen_2026, tr);
        }
    }
    for tr in long_top.iter().chain(med_top.iter()).chain(short_top.iter()) {
        push_unique_track(&mut top_2026_tracks, &mut seen_2026, tr);
        if top_2026_tracks.len() >= 40 {
            break;
        }
    }
    let top_2026 = if !top_2026_tracks.is_empty() {
        let pl = Playlist {
            id: "mix:top-2026".into(),
            name: "Твои топ-треки 2026".into(),
            owner: "Итоги 2026 • Spotify".into(),
            description: "Главные треки 2026 года по статистике твоих прослушиваний".into(),
            image_url: pick_distinct_cover(&top_2026_tracks, &mut used_covers),
            accent: Color::from_rgb(29.0 / 255.0, 145.0 / 255.0, 88.0 / 255.0),
            tracks: top_2026_tracks,
        };
        mixes.push(pl.clone());
        Some(pl)
    } else {
        None
    };

    // 1. "На повторе" (short-term top tracks + recent repeats, deduplicated)
    let mut repeat_tracks: Vec<Track> = Vec::new();
    let mut seen_rep = HashSet::new();
    for tr in short_top.iter().chain(recent_tracks.iter()) {
        push_unique_track(&mut repeat_tracks, &mut seen_rep, tr);
        if repeat_tracks.len() >= 25 {
            break;
        }
    }
    if !repeat_tracks.is_empty() {
        mixes.push(Playlist {
            id: "mix:on-repeat".into(),
            name: "На повторе".into(),
            owner: "Только для вас".into(),
            description: "Треки, которые вы слушаете чаще всего".into(),
            image_url: pick_distinct_cover(&repeat_tracks, &mut used_covers),
            accent: Color::from_rgb(28.0 / 255.0, 96.0 / 255.0, 112.0 / 255.0),
            tracks: repeat_tracks,
        });
    }

    // 2. Daily Mix #1 .. #4 — distinct artist clusters combining recent/top + catalog tracks (no duplicates)
    let accents = [
        Color::from_rgb(138.0 / 255.0, 38.0 / 255.0, 78.0 / 255.0),
        Color::from_rgb(44.0 / 255.0, 96.0 / 255.0, 148.0 / 255.0),
        Color::from_rgb(154.0 / 255.0, 86.0 / 255.0, 28.0 / 255.0),
        Color::from_rgb(46.0 / 255.0, 124.0 / 255.0, 82.0 / 255.0),
    ];

    for idx in 0..4 {
        let mut tracks = Vec::new();
        let mut seen = HashSet::new();
        let primary_a = artist_pools.get(idx);
        let secondary_a = artist_pools.get((idx + 1) % artist_pools.len().max(1));

        // Pull user's own tracks matching anchor artist(s) first
        if let Some(anchor) = unique_artist_names.get(idx) {
            for tr in &user_pool {
                if tr.artist.to_lowercase().contains(&anchor.to_lowercase()) {
                    push_unique_track(&mut tracks, &mut seen, tr);
                }
            }
        }
        // Interleave fresh artist catalog hits
        let p1 = primary_a.map(|v| v.as_slice()).unwrap_or(&[]);
        let p2 = secondary_a.map(|v| v.as_slice()).unwrap_or(&[]);
        for j in 0..10 {
            if let Some(tr) = p1.get(j) {
                push_unique_track(&mut tracks, &mut seen, tr);
            }
            if let Some(tr) = p2.get(j) {
                push_unique_track(&mut tracks, &mut seen, tr);
            }
        }
        // Top up from distinct stride into user_pool so each mix differs even with fewer seed artists
        if tracks.len() < 15 && !user_pool.is_empty() {
            for step in 0..user_pool.len() {
                let tr = &user_pool[(idx * 7 + step * 3) % user_pool.len()];
                if push_unique_track(&mut tracks, &mut seen, tr) && tracks.len() >= 20 {
                    break;
                }
            }
        }
        if tracks.is_empty() {
            continue;
        }
        tracks.truncate(25);
        let desc = build_artist_summary(&tracks);
        mixes.push(Playlist {
            id: format!("mix:daily-{}", idx + 1),
            name: format!("Микс дня #{}", idx + 1),
            owner: "Только для вас".into(),
            description: desc,
            image_url: pick_distinct_cover(&tracks, &mut used_covers),
            accent: accents[idx],
            tracks,
        });
    }

    // 3. "Открытия недели" — catalog tracks from favorite artists that user hasn't liked yet
    let mut discover_tracks = Vec::new();
    let mut seen_disc = HashSet::new();
    for pool in &artist_pools {
        for tr in pool.iter().skip(1) {
            if !liked_ids.contains(&tr.id) {
                push_unique_track(&mut discover_tracks, &mut seen_disc, tr);
            }
        }
    }
    discover_tracks.truncate(25);
    if !discover_tracks.is_empty() {
        mixes.push(Playlist {
            id: "mix:discover-weekly".into(),
            name: "Открытия недели".into(),
            owner: "Только для вас".into(),
            description: "Новые рекомендации на основе вашего вкуса".into(),
            image_url: pick_distinct_cover(&discover_tracks, &mut used_covers),
            accent: Color::from_rgb(74.0 / 255.0, 52.0 / 255.0, 128.0 / 255.0),
            tracks: discover_tracks,
        });
    }

    // 4. "Рекомендуемые станции" (server-fetched radio mixes seeded by top artists & tracks)
    let mut recommended_stations = Vec::new();
    let station_accents = [
        Color::from_rgb(56.0 / 255.0, 92.0 / 255.0, 122.0 / 255.0),
        Color::from_rgb(112.0 / 255.0, 52.0 / 255.0, 94.0 / 255.0),
        Color::from_rgb(78.0 / 255.0, 108.0 / 255.0, 58.0 / 255.0),
        Color::from_rgb(128.0 / 255.0, 74.0 / 255.0, 44.0 / 255.0),
    ];
    for (idx, name) in unique_artist_names.iter().take(3).enumerate() {
        let mut st_tracks = Vec::new();
        let mut seen = HashSet::new();
        if let Some(pool) = artist_pools.get(idx) {
            for tr in pool {
                push_unique_track(&mut st_tracks, &mut seen, tr);
            }
        }
        // Blend compatible artist/user tracks for radio flow
        let next_pool = artist_pools.get((idx + 1) % artist_pools.len().max(1));
        if let Some(pool2) = next_pool {
            for tr in pool2.iter().take(6) {
                push_unique_track(&mut st_tracks, &mut seen, tr);
            }
        }
        if !st_tracks.is_empty() {
            let desc = format!("Радио по артисту {name} • {}", build_artist_summary(&st_tracks));
            recommended_stations.push(Playlist {
                id: format!("station:artist:{idx}"),
                name: format!("Станция: {name}"),
                owner: "Рекомендуемая станция".into(),
                description: desc,
                image_url: pick_distinct_cover(&st_tracks, &mut used_covers),
                accent: station_accents[idx % station_accents.len()],
                tracks: st_tracks,
            });
        }
    }
    if !is_rate_limited() {
        let hits_q = if let Some(first_genre) = seed_artists.iter().find_map(|a| a.genres.first()) {
            first_genre.clone()
        } else {
            "top hits 2026".to_string()
        };
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        let vibe_tracks = search_tracks_by_query(&http, token, &hits_q, &liked_ids).await;
        if !vibe_tracks.is_empty() {
            let label = if let Some(r) = recent_tracks.first() {
                format!("Радио: {}", r.title)
            } else {
                "Станция: Хиты 2026".into()
            };
            recommended_stations.push(Playlist {
                id: "station:vibe:2026".into(),
                name: label,
                owner: "Рекомендуемая станция".into(),
                description: build_artist_summary(&vibe_tracks),
                image_url: pick_distinct_cover(&vibe_tracks, &mut used_covers),
                accent: station_accents[3],
                tracks: vibe_tracks,
            });
        }
    }

    // 5. Server Featured Playlists & Shows (2026 hits + podcasts) in 1–2 staggered calls
    let mut featured_playlists: Vec<Playlist> = Vec::new();
    let mut shows: Vec<ShowSummary> = Vec::new();
    if !is_rate_limited() {
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        if let Ok(mut url) = url::Url::parse("https://api.spotify.com/v1/search") {
            url.query_pairs_mut()
                .append_pair("q", "Top Hits 2026")
                .append_pair("type", "playlist,show")
                .append_pair("limit", "10");
            if let Ok(resp) = spotify_get(&http, url.as_str(), token).await {
                if resp.status().is_success() {
                    if let Ok(parsed) = resp.json::<SearchApiResponse>().await {
                        if let Some(pls) = parsed.playlists {
                            for pl in pls.items.into_iter().flatten() {
                                if !featured_playlists.iter().any(|x| x.id == pl.id) {
                                    featured_playlists.push(Playlist {
                                        id: pl.id,
                                        name: pl.name,
                                        owner: pl.owner.display_name.unwrap_or_else(|| "Spotify".into()),
                                        description: pl.description.unwrap_or_default(),
                                        image_url: pick_image(&pl.images),
                                        accent: Color::from_rgb(40.0 / 255.0, 62.0 / 255.0, 74.0 / 255.0),
                                        tracks: Vec::new(),
                                    });
                                }
                            }
                        }
                        if let Some(sh) = parsed.shows {
                            for s in sh.items.into_iter().flatten() {
                                if !shows.iter().any(|x| x.id == s.id) {
                                    shows.push(map_show(s));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if !is_rate_limited() {
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        if let Ok(resp) = spotify_get(&http, "https://api.spotify.com/v1/me/shows?limit=10", token).await {
            if resp.status().is_success() {
                if let Ok(saved) = resp.json::<SavedShowsPage>().await {
                    for item in saved.items {
                        let mapped = map_show(item.show);
                        if !shows.iter().any(|x| x.id == mapped.id) {
                            shows.insert(0, mapped);
                        }
                    }
                }
            }
        }
    }

    // Order personalized Daily Mixes harmonically using real audio features
    let mut candidate_ids: Vec<String> = Vec::new();
    let mut seen_feat = HashSet::new();
    for m in &mixes {
        for tr in &m.tracks {
            if !tr.id.is_empty() && seen_feat.insert(tr.id.clone()) {
                candidate_ids.push(tr.id.clone());
            }
        }
    }
    let feat_map = fetch_audio_features(&candidate_ids, proxy_url).await;
    for m in &mut mixes {
        if m.id.starts_with("mix:daily-") || m.id == "mix:discover-weekly" {
            smart_order_for_mix(&mut m.tracks, &feat_map);
        }
    }

    PersonalizedHomeContent {
        daily_mixes: mixes,
        recommended_stations,
        featured_playlists,
        top_2026,
        shows,
    }
}

#[derive(Deserialize)]
struct ReccoBeatsResponse {
    #[serde(default)]
    content: Vec<ReccoBeatsItem>,
}

#[derive(Deserialize)]
struct ReccoBeatsItem {
    #[serde(default)]
    href: String,
    #[serde(default)]
    tempo: Option<f32>,
    #[serde(default)]
    key: Option<i32>,
    #[serde(default)]
    mode: Option<i32>,
    #[serde(default)]
    energy: Option<f32>,
}

pub async fn fetch_audio_features(
    track_ids: &[String],
    proxy_url: &str,
) -> HashMap<String, TrackMixFeatures> {
    let mut out = HashMap::new();
    let clean_ids: Vec<String> = track_ids
        .iter()
        .filter(|id| !id.trim().is_empty() && id.len() >= 10)
        .cloned()
        .collect();
    if clean_ids.is_empty() {
        return out;
    }
    let Ok(http) = build_http_client(proxy_url) else {
        return out;
    };

    let mut futs = Vec::new();
    for chunk in clean_ids.chunks(40) {
        let joined = chunk.join(",");
        let cli = http.clone();
        futs.push(async move {
            let url = format!("https://api.reccobeats.com/v1/audio-features?ids={joined}");
            let Ok(resp) = cli
                .get(url)
                .timeout(std::time::Duration::from_secs(5))
                .header("User-Agent", "spotify-rust/0.1")
                .send()
                .await
            else {
                return Vec::new();
            };
            if !resp.status().is_success() {
                return Vec::new();
            }
            resp.json::<ReccoBeatsResponse>()
                .await
                .map(|r| r.content)
                .unwrap_or_default()
        });
    }

    for items in futures_util::future::join_all(futs).await {
        for item in items {
            let Some(sp_id) = item.href.rsplit('/').next().filter(|s| !s.is_empty()) else {
                continue;
            };
            let bpm = item
                .tempo
                .map(|t| t.round().clamp(55.0, 220.0) as u16)
                .unwrap_or(120);
            let k = item.key.unwrap_or(0);
            let m = item.mode.unwrap_or(1);
            let (camelot_num, camelot_is_major, camelot, key_color) = camelot_from_spotify(k, m);
            let energy = item.energy.unwrap_or(0.6).clamp(0.05, 1.0);
            out.insert(
                sp_id.to_string(),
                TrackMixFeatures {
                    bpm,
                    camelot_num,
                    camelot_is_major,
                    camelot,
                    key_color,
                    energy,
                    is_real: true,
                },
            );
        }
    }
    out
}

pub async fn fetch_recent_tracks(token: &str, proxy_url: &str) -> Result<Vec<Track>, String> {
    let http = build_http_client(proxy_url)?;
    let res = spotify_get(
        &http,
        "https://api.spotify.com/v1/me/player/recently-played?limit=15",
        token,
    )
    .await?;
    if !res.status().is_success() {
        return Ok(Vec::new());
    }
    let page: RecentlyPlayedPage = res.json().await.map_err(|e| e.to_string())?;
    let mut seen = HashSet::new();
    let mut tracks = Vec::new();
    for item in page.items {
        let tr = map_track(item.track, false);
        if !tr.id.is_empty() && seen.insert(tr.id.clone()) {
            tracks.push(tr);
        }
    }
    Ok(tracks)
}

pub fn parse_embed_playlist_html(html: &str) -> Vec<Track> {
    let marker = "<script id=\"__NEXT_DATA__\" type=\"application/json\">";
    let Some(start) = html.find(marker) else {
        return Vec::new();
    };
    let rest = &html[start + marker.len()..];
    let Some(end) = rest.find("</script>") else {
        return Vec::new();
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&rest[..end]) else {
        return Vec::new();
    };
    let entity = &val["props"]["pageProps"]["state"]["data"]["entity"];
    let album_fallback = entity["title"].as_str().unwrap_or("Playlist").to_string();
    let cover_fallback = entity["coverArt"]["sources"]
        .as_array()
        .and_then(|arr| arr.last())
        .and_then(|item| item["url"].as_str())
        .map(|s| upgrade_cover_url(s.to_string()));

    let Some(list) = entity["trackList"].as_array() else {
        return Vec::new();
    };

    list.iter()
        .filter_map(|item| {
            let uri = item["uri"].as_str().unwrap_or_default();
            let id = uri.strip_prefix("spotify:track:")?.trim().to_string();
            if id.is_empty() {
                return None;
            }
            let title = item["title"].as_str().unwrap_or("Track").to_string();
            let artist = item["subtitle"].as_str().unwrap_or("Spotify").to_string();
            let dur_ms = item["duration"].as_u64().unwrap_or(0);
            Some(Track {
                id,
                title,
                artist,
                artist_id: None,
                album: album_fallback.clone(),
                album_id: None,
                duration_secs: (dur_ms / 1000) as u32,
                liked: false,
                cover_url: cover_fallback.clone(),
            })
        })
        .collect()
}

async fn fetch_embed_playlist_tracks(
    http: &reqwest::Client,
    playlist_id: &str,
) -> Result<Vec<Track>, String> {
    let url = format!("https://open.spotify.com/embed/playlist/{playlist_id}");
    let resp = http
        .get(&url)
        .header(
            reqwest::header::USER_AGENT,
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Embed HTTP {}", resp.status()));
    }
    let html = resp.text().await.map_err(|e| e.to_string())?;
    let tracks = parse_embed_playlist_html(&html);
    if tracks.is_empty() {
        Err("Embed trackList empty".to_string())
    } else {
        Ok(tracks)
    }
}

pub async fn fetch_playlist_tracks(
    token: &str,
    proxy_url: &str,
    playlist_id: &str,
    title_hint: &str,
) -> Result<Vec<Track>, String> {
    let http = build_http_client(proxy_url)?;
    let parse_items = |page: PlaylistTracksPage| -> Vec<Track> {
        page.items
            .into_iter()
            .filter_map(|i| i.track.or(i.item))
            .map(|t| map_track(t, false))
            .collect()
    };

    let url = format!("https://api.spotify.com/v1/playlists/{playlist_id}/tracks?limit=100");
    let res = spotify_get(&http, &url, token).await?;
    let status = res.status();
    let txt = if status.is_success() {
        let page: PlaylistTracksPage = res.json().await.map_err(|e| e.to_string())?;
        let tracks = parse_items(page);
        if !tracks.is_empty() {
            return Ok(tracks);
        }
        String::new()
    } else {
        res.text().await.unwrap_or_default()
    };

    // Spotify 2026 endpoints may serve /items or restrict third-party public playlists with 403
    if !is_rate_limited() {
        let items_url =
            format!("https://api.spotify.com/v1/playlists/{playlist_id}/items?limit=100");
        if let Ok(res2) = spotify_get(&http, &items_url, token).await {
            if res2.status().is_success() {
                if let Ok(page2) = res2.json::<PlaylistTracksPage>().await {
                    let tracks2 = parse_items(page2);
                    if !tracks2.is_empty() {
                        return Ok(tracks2);
                    }
                }
            }
        }
    }

    // Public/search playlists return 403 in 2026 Dev Mode; fetch exact tracklist from official Spotify embed
    if let Ok(embed_tracks) = fetch_embed_playlist_tracks(&http, playlist_id).await {
        app_log(&format!(
            "playlist {playlist_id} loaded {} exact tracks via Spotify embed (API HTTP {status})",
            embed_tracks.len()
        ));
        return Ok(embed_tracks);
    }

    if !title_hint.trim().is_empty() && !is_rate_limited() {
        let fallback = search_tracks_by_query(&http, token, title_hint, &HashSet::new()).await;
        if !fallback.is_empty() {
            app_log(&format!(
                "playlist {playlist_id} returned HTTP {status}; populated {} fallback search tracks for '{title_hint}'",
                fallback.len()
            ));
            return Ok(fallback);
        }
    }

    Err(format_api_error("Playlist tracks error", status, &txt))
}

pub async fn search_artist_popular_tracks(
    token: &str,
    proxy_url: &str,
    artist_name: &str,
) -> Vec<Track> {
    let Ok(http) = build_http_client(proxy_url) else {
        return Vec::new();
    };
    search_artist_tracks(&http, token, artist_name, &HashSet::new()).await
}

pub async fn check_artist_followed(token: &str, proxy_url: &str, artist_id: &str) -> bool {
    if artist_id.is_empty() {
        return false;
    }
    let Ok(http) = build_http_client(proxy_url) else {
        return false;
    };
    let Ok(mut url) = url::Url::parse("https://api.spotify.com/v1/me/library/contains") else {
        return false;
    };
    url.query_pairs_mut()
        .append_pair("uris", &format!("spotify:artist:{artist_id}"));
    let Ok(res) = http.get(url).bearer_auth(token).send().await else {
        return false;
    };
    if !res.status().is_success() {
        return false;
    }
    res.json::<Vec<bool>>()
        .await
        .ok()
        .and_then(|v| v.first().copied())
        .unwrap_or(false)
}

pub async fn set_artist_followed(
    token: &str,
    proxy_url: &str,
    artist_id: &str,
    follow: bool,
) -> Result<(), String> {
    if artist_id.is_empty() {
        return Ok(());
    }
    let http = build_http_client(proxy_url)?;
    let mut url =
        url::Url::parse("https://api.spotify.com/v1/me/library").map_err(|e| e.to_string())?;
    url.query_pairs_mut()
        .append_pair("uris", &format!("spotify:artist:{artist_id}"));
    let req = if follow {
        http.put(url).header(reqwest::header::CONTENT_LENGTH, 0)
    } else {
        http.delete(url).header(reqwest::header::CONTENT_LENGTH, 0)
    };
    let res = req.bearer_auth(token).send().await.map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        let status = res.status();
        let txt = res.text().await.unwrap_or_default();
        return Err(format_api_error("Follow error", status, &txt));
    }
    Ok(())
}

pub async fn fetch_artist_detail(
    token: &str,
    proxy_url: &str,
    artist_id: &str,
) -> Result<(ArtistSummary, Vec<AlbumSummary>), String> {
    let http = build_http_client(proxy_url)?;
    let artist_url = format!("https://api.spotify.com/v1/artists/{artist_id}");
    let albums_url = format!(
        "https://api.spotify.com/v1/artists/{artist_id}/albums?include_groups=album,single&limit=10"
    );
    let (artist_res, albums_res) = tokio::join!(
        spotify_get(&http, &artist_url, token),
        spotify_get(&http, &albums_url, token),
    );

    let artist_resp = artist_res?;
    if !artist_resp.status().is_success() {
        let status = artist_resp.status();
        let txt = artist_resp.text().await.unwrap_or_default();
        return Err(format_api_error("Artist error", status, &txt));
    }
    let artist_full: ApiArtistFull = artist_resp.json().await.map_err(|e| e.to_string())?;
    let summary = map_artist(artist_full);

    let mut albums = Vec::new();
    if let Ok(al_resp) = albums_res {
        if al_resp.status().is_success() {
            if let Ok(page) = al_resp.json::<ApiAlbumPage>().await {
                albums = page.items.into_iter().flatten().map(map_album).collect();
            }
        }
    }
    Ok((summary, albums))
}

pub async fn fetch_album_detail(
    token: &str,
    proxy_url: &str,
    album_id: &str,
) -> Result<AlbumSummary, String> {
    let http = build_http_client(proxy_url)?;
    let url = format!("https://api.spotify.com/v1/albums/{album_id}");
    let res = spotify_get(&http, &url, token).await?;
    if !res.status().is_success() {
        let status = res.status();
        let txt = res.text().await.unwrap_or_default();
        return Err(format_api_error("Album error", status, &txt));
    }
    let detail: ApiAlbumDetail = res.json().await.map_err(|e| e.to_string())?;
    let cover_url = pick_image(&detail.images);
    let artist = detail
        .artists
        .into_iter()
        .map(|a| a.name)
        .collect::<Vec<_>>()
        .join(", ");
    let album_name = detail.name.clone();
    let album_id_str = detail.id.clone();

    let tracks = detail
        .tracks
        .items
        .into_iter()
        .map(|t| {
            let first_artist_id = t.artists.first().and_then(|a| a.id.clone());
            let tr_artist = t
                .artists
                .into_iter()
                .map(|a| a.name)
                .collect::<Vec<_>>()
                .join(", ");
            Track {
                id: t.id.unwrap_or_default(),
                title: t.name,
                artist: tr_artist,
                artist_id: first_artist_id,
                album: album_name.clone(),
                album_id: Some(album_id_str.clone()),
                duration_secs: t.duration_ms / 1000,
                liked: false,
                cover_url: cover_url.clone(),
            }
        })
        .collect();

    Ok(AlbumSummary {
        id: detail.id,
        name: detail.name,
        artist,
        release_year: detail.release_date.chars().take(4).collect(),
        image_url: cover_url,
        accent: Color::from_rgb(56.0 / 255.0, 56.0 / 255.0, 66.0 / 255.0),
        tracks,
    })
}

pub async fn search_catalog(
    token: &str,
    proxy_url: &str,
    query: &str,
) -> Result<CatalogSearchResult, String> {
    let http = build_http_client(proxy_url)?;
    let mut url =
        url::Url::parse("https://api.spotify.com/v1/search").map_err(|e| e.to_string())?;
    url.query_pairs_mut()
        .append_pair("q", query)
        .append_pair("type", "track,artist,album,playlist")
        .append_pair("limit", "10");

    let res = spotify_get(&http, url.as_str(), token).await?;

    if !res.status().is_success() {
        let status = res.status();
        let txt = res.text().await.unwrap_or_default();
        return Err(format_api_error("Search error", status, &txt));
    }

    let parsed: SearchApiResponse = res.json().await.map_err(|e| e.to_string())?;
    let tracks = parsed
        .tracks
        .map(|p| {
            p.items
                .into_iter()
                .flatten()
                .map(|t| map_track(t, false))
                .collect()
        })
        .unwrap_or_default();
    let artists = parsed
        .artists
        .map(|p| p.items.into_iter().flatten().map(map_artist).collect())
        .unwrap_or_default();
    let albums = parsed
        .albums
        .map(|p| p.items.into_iter().flatten().map(map_album).collect())
        .unwrap_or_default();
    let playlists = parsed
        .playlists
        .map(|p| {
            p.items
                .into_iter()
                .flatten()
                .map(|pl| Playlist {
                    id: pl.id,
                    name: pl.name,
                    owner: pl.owner.display_name.unwrap_or_else(|| "Spotify".into()),
                    description: pl.description.unwrap_or_default(),
                    image_url: pick_image(&pl.images),
                    accent: Color::from_rgb(40.0 / 255.0, 62.0 / 255.0, 74.0 / 255.0),
                    tracks: Vec::new(),
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(CatalogSearchResult {
        query: query.to_string(),
        tracks,
        artists,
        albums,
        playlists,
    })
}

pub async fn set_track_liked(
    token: &str,
    proxy_url: &str,
    track_id: &str,
    liked: bool,
) -> Result<(), String> {
    if track_id.is_empty() {
        return Ok(());
    }
    let http = build_http_client(proxy_url)?;
    let mut url =
        url::Url::parse("https://api.spotify.com/v1/me/library").map_err(|e| e.to_string())?;
    url.query_pairs_mut()
        .append_pair("uris", &format!("spotify:track:{track_id}"));
    let req = if liked {
        http.put(url).header(reqwest::header::CONTENT_LENGTH, 0)
    } else {
        http.delete(url).header(reqwest::header::CONTENT_LENGTH, 0)
    };
    let res = req.bearer_auth(token).send().await.map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        let status = res.status();
        let txt = res.text().await.unwrap_or_default();
        return Err(format_api_error("Like error", status, &txt));
    }
    Ok(())
}

#[derive(Deserialize)]
struct LyricsPlusResponse {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    lyrics: Vec<LyricsPlusLine>,
    #[serde(default)]
    metadata: Option<LyricsPlusMeta>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LyricsPlusMeta {
    #[serde(default)]
    title: String,
    #[serde(default)]
    artist: String,
    #[serde(default)]
    total_duration: String,
}

fn parse_lp_total_duration_secs(raw: &str) -> Option<f32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((m, s)) = trimmed.split_once(':') {
        let mins: f32 = m.trim().parse().ok()?;
        let secs: f32 = s.trim().parse().ok()?;
        return Some(mins * 60.0 + secs);
    }
    trimmed.parse::<f32>().ok()
}

fn is_mismatch_variant(req_title: &str, ret_title: &str) -> bool {
    let req_l = req_title.to_lowercase();
    let ret_l = ret_title.to_lowercase();
    for tag in [
        "remix",
        "rework",
        "live",
        "acoustic",
        "sped up",
        "slowed",
        "instrumental",
        "karaoke",
        "cover",
        "vip",
    ] {
        if ret_l.contains(tag) && !req_l.contains(tag) {
            return true;
        }
    }
    false
}

fn rus_to_latin_fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.to_lowercase().chars() {
        match ch {
            'а' => out.push('a'),
            'б' => out.push('b'),
            'в' => out.push('v'),
            'г' => out.push('g'),
            'д' => out.push('d'),
            'е' | 'ё' | 'э' => out.push('e'),
            'ж' => out.push_str("zh"),
            'з' => out.push('z'),
            'и' | 'й' => out.push('i'),
            'к' => out.push('k'),
            'л' => out.push('l'),
            'м' => out.push('m'),
            'н' => out.push('n'),
            'о' => out.push('o'),
            'п' => out.push('p'),
            'р' => out.push('r'),
            'с' => out.push('s'),
            'т' => out.push('t'),
            'у' => out.push('u'),
            'ф' => out.push('f'),
            'х' => out.push('h'),
            'ц' => out.push_str("ts"),
            'ч' => out.push_str("ch"),
            'ш' => out.push_str("sh"),
            'щ' => out.push_str("shch"),
            'ы' => out.push('y'),
            'ю' => out.push_str("yu"),
            'я' => out.push_str("ya"),
            'ь' | 'ъ' => {}
            'a'..='z' | '0'..='9' => out.push(ch),
            _ if ch.is_alphanumeric() => out.push(ch),
            _ => out.push(' '),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn artists_match(req: &str, cand: &str) -> bool {
    let r = req.trim().to_lowercase();
    let c = cand.trim().to_lowercase();
    if r.is_empty() || c.is_empty() {
        return false;
    }
    if r.contains(&c) || c.contains(&r) {
        return true;
    }
    let rf = rus_to_latin_fold(&r);
    let cf = rus_to_latin_fold(&c);
    !rf.is_empty() && !cf.is_empty() && (rf.contains(&cf) || cf.contains(&rf))
}

#[derive(Deserialize)]
struct LyricsPlusLine {
    #[serde(default)]
    time: u64,
    #[serde(default)]
    text: String,
    #[serde(default)]
    syllabus: Vec<LyricsPlusSyllable>,
}

#[derive(Deserialize)]
struct LyricsPlusSyllable {
    #[serde(default)]
    time: u64,
    #[serde(default)]
    duration: u64,
    #[serde(default)]
    text: String,
}

async fn fetch_lyricsplus_word_synced(
    http: &reqwest::Client,
    track_key: &str,
    artist: &str,
    title: &str,
    duration_secs: u32,
) -> Option<LyricsData> {
    let mut url = url::Url::parse("https://lyricsplus.binimum.org/v2/lyrics/get").ok()?;
    {
        let mut qp = url.query_pairs_mut();
        qp.append_pair("title", title);
        qp.append_pair("artist", artist);
        if duration_secs > 0 {
            qp.append_pair("duration", &duration_secs.to_string());
        }
    }
    let resp = http
        .get(url)
        .timeout(std::time::Duration::from_secs(4))
        .header("User-Agent", "spotify-rust/0.1")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let parsed: LyricsPlusResponse = resp.json().await.ok()?;

    // Reject wrong versions (e.g. 2:45 EDM remix matched for a 5:06 original song!)
    if let Some(meta) = &parsed.metadata {
        if !meta.title.is_empty() && is_mismatch_variant(title, &meta.title) {
            return None;
        }
        if duration_secs > 0 {
            if let Some(lp_dur) = parse_lp_total_duration_secs(&meta.total_duration) {
                if (lp_dur - duration_secs as f32).abs() > 6.5 {
                    return None;
                }
            }
        }
        // When both artist names are ASCII/Latin, verify at least one meaningful word overlaps
        if !meta.artist.is_empty() && artist.is_ascii() && meta.artist.is_ascii() {
            let a_low = artist.to_lowercase();
            let m_low = meta.artist.to_lowercase();
            let word_match = a_low
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| w.len() >= 3)
                .any(|w| m_low.contains(w));
            if !word_match {
                return None;
            }
        }
    }
    let is_word = parsed.kind.eq_ignore_ascii_case("Word");
    let mut lines = Vec::new();
    let mut has_syllables = false;

    for l in parsed.lyrics {
        let trimmed = l.text.trim();
        if trimmed.is_empty() && l.syllabus.is_empty() {
            continue;
        }
        let syllables: Vec<LyricSyllable> = if is_word && !l.syllabus.is_empty() {
            has_syllables = true;
            l.syllabus
                .into_iter()
                .filter(|s| !s.text.is_empty())
                .map(|s| LyricSyllable {
                    start_secs: s.time as f32 / 1000.0,
                    end_secs: (s.time.saturating_add(s.duration.max(40))) as f32 / 1000.0,
                    text: s.text,
                })
                .collect()
        } else {
            Vec::new()
        };
        let line_text = if !trimmed.is_empty() {
            trimmed.to_string()
        } else {
            syllables.iter().map(|s| s.text.as_str()).collect::<String>()
        };
        if line_text.trim().is_empty() {
            continue;
        }
        let end_secs = syllables.last().map(|s| s.end_secs);
        lines.push(LyricLine {
            time_secs: Some(l.time as f32 / 1000.0),
            end_secs,
            text: line_text,
            syllables,
        });
    }

    if lines.is_empty() {
        None
    } else {
        Some(LyricsData {
            track_key: track_key.to_string(),
            synced: true,
            word_synced: has_syllables,
            lines,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrcLibEntry {
    artist_name: Option<String>,
    duration: Option<f64>,
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
}

pub async fn fetch_lyrics(
    artist: &str,
    title: &str,
    album: &str,
    duration_secs: u32,
    proxy_url: &str,
) -> Result<LyricsData, String> {
    let http = build_http_client(proxy_url)?;
    let track_key = format!("{artist}|{title}");
    let clean_artist = artist.split(',').next().unwrap_or(artist).trim();

    // 1. Try LyricsPlus (if Word-synced return immediately; keep Line-synced as strong backup)
    let lp_data =
        fetch_lyricsplus_word_synced(&http, &track_key, clean_artist, title, duration_secs).await;
    if let Some(word_data) = &lp_data {
        if word_data.word_synced {
            return Ok(word_data.clone());
        }
    }

    // 2. Try LRCLIB exact match
    let mut get_url = url::Url::parse("https://lrclib.net/api/get").map_err(|e| e.to_string())?;
    {
        let mut qp = get_url.query_pairs_mut();
        qp.append_pair("artist_name", clean_artist);
        qp.append_pair("track_name", title);
        if !album.is_empty() {
            qp.append_pair("album_name", album);
        }
        if duration_secs > 0 {
            qp.append_pair("duration", &duration_secs.to_string());
        }
    }

    if let Ok(resp) = http
        .get(get_url)
        .header("User-Agent", "spotify-rust/0.1")
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(entry) = resp.json::<LrcLibEntry>().await {
                if let Some(data) = build_lyrics_data(&track_key, entry) {
                    if data.synced || lp_data.is_none() {
                        return Ok(data);
                    }
                }
            }
        }
    }

    if let Some(lp) = lp_data {
        return Ok(lp);
    }

    // 3. Fallback to LRCLIB search matching both artist name and duration
    let mut search_url =
        url::Url::parse("https://lrclib.net/api/search").map_err(|e| e.to_string())?;
    search_url
        .query_pairs_mut()
        .append_pair("track_name", title);

    let resp = http
        .get(search_url)
        .header("User-Agent", "spotify-rust/0.1")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err("Lyrics not found".into());
    }
    let list: Vec<LrcLibEntry> = resp.json().await.map_err(|e| e.to_string())?;
    let target_dur = duration_secs as f64;
    let best = list
        .into_iter()
        .filter(|e| e.synced_lyrics.is_some() || e.plain_lyrics.is_some())
        .min_by_key(|e| {
            let sync_penalty = if e.synced_lyrics.is_some() { 0_i64 } else { 10_000 };
            let artist_match = e
                .artist_name
                .as_deref()
                .map(|a| artists_match(clean_artist, a))
                .unwrap_or(false);
            let artist_penalty = if artist_match { 0_i64 } else { 5_000 };
            let dur_diff = match e.duration {
                Some(d) if target_dur > 0.0 => (d - target_dur).abs() as i64,
                _ => 30,
            };
            sync_penalty + artist_penalty + dur_diff
        })
        .ok_or_else(|| "Lyrics not found".to_string())?;

    build_lyrics_data(&track_key, best).ok_or_else(|| "Lyrics not found".to_string())
}

fn build_lyrics_data(track_key: &str, entry: LrcLibEntry) -> Option<LyricsData> {
    if let Some(synced) = entry.synced_lyrics.as_deref() {
        let lines = parse_lrc_lines(synced);
        if !lines.is_empty() {
            return Some(LyricsData {
                track_key: track_key.to_string(),
                synced: true,
                word_synced: false,
                lines,
            });
        }
    }
    if let Some(plain) = entry.plain_lyrics.as_deref() {
        let lines: Vec<LyricLine> = plain
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .map(|l| LyricLine {
                time_secs: None,
                end_secs: None,
                text: l.to_string(),
                syllables: Vec::new(),
            })
            .collect();
        if !lines.is_empty() {
            return Some(LyricsData {
                track_key: track_key.to_string(),
                synced: false,
                word_synced: false,
                lines,
            });
        }
    }
    None
}

pub(crate) fn parse_lrc_lines(raw: &str) -> Vec<LyricLine> {
    let mut out: Vec<LyricLine> = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix('[') else {
            continue;
        };
        let Some((ts_str, lyric)) = rest.split_once(']') else {
            continue;
        };
        let Some(time_secs) = parse_lrc_timestamp(ts_str) else {
            continue;
        };
        let text = lyric.trim();
        if text.is_empty() {
            if let Some(prev) = out.last_mut() {
                if prev.end_secs.is_none() && prev.time_secs.is_some_and(|t| time_secs > t + 0.3) {
                    prev.end_secs = Some(time_secs);
                }
            }
            continue;
        }
        out.push(LyricLine {
            time_secs: Some(time_secs),
            end_secs: None,
            text: text.to_string(),
            syllables: Vec::new(),
        });
    }
    out
}

fn parse_lrc_timestamp(ts: &str) -> Option<f32> {
    let (min_s, sec_s) = ts.split_once(':')?;
    let mins: f32 = min_s.trim().parse().ok()?;
    let secs: f32 = sec_s.trim().parse().ok()?;
    let total = mins * 60.0 + secs;
    if total.is_finite() && total >= 0.0 {
        Some(total)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artists_match_cyrillic_and_latin() {
        assert!(artists_match("Masha i Medvedi", "Маша и Медведи"));
        assert!(artists_match("Masha i Medvedi", "Маша И Медведи"));
        assert!(!artists_match("Masha i Medvedi", "Три дня дождя"));
    }

    #[test]
    fn lrc_empty_line_sets_end_secs() {
        let raw = "[01:34.90] Залей меня\n[01:42.25] \n[01:44.58] Снегом талым.";
        let lines = parse_lrc_lines(raw);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].end_secs, Some(102.25));
        assert_eq!(lines[1].end_secs, None);
    }

    #[test]
    fn extract_code_from_callback_parses_urls() {
        assert_eq!(
            extract_code_from_callback("rustify://callback?code=AQDeep987").as_deref(),
            Some("AQDeep987")
        );
        assert_eq!(
            extract_code_from_callback("http://127.0.0.1:8888/callback?code=AQB123xyz&state=ok").as_deref(),
            Some("AQB123xyz")
        );
        assert_eq!(
            extract_code_from_callback("code=AQD999&foo=bar").as_deref(),
            Some("AQD999")
        );
        assert_eq!(extract_code_from_callback("").as_deref(), None);
    }

    #[test]
    fn deep_link_ipc_round_trips_code() {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let ipc_file = ipc_port_path();
        if let Some(p) = ipc_file.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        std::fs::write(&ipc_file, port.to_string()).unwrap();
        let _guard = IpcPortGuard(ipc_file);

        let srv = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(sock.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let _ = sock.write_all(b"OK\n");
            let _ = sock.flush();
            line
        });

        let ok = forward_deep_link_to_running_app("rustify://callback?code=AQRoundTrip42");
        assert!(ok);
        let received = srv.join().unwrap();
        assert_eq!(
            extract_code_from_callback(&received).as_deref(),
            Some("AQRoundTrip42")
        );
    }

    #[test]
    fn embed_next_data_parses_real_tracks() {
        let html = r#"<html><head><script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"state":{"data":{"entity":{"title":"GTA SA KDUST","coverArt":{"sources":[{"url":"https://mosaic.scdn.co/60/abc"}]},"trackList":[{"uri":"spotify:track:28OaEH5Baa8RRloKvFGBWu","title":"Young Turks","subtitle":"Rod Stewart","duration":302413},{"uri":"spotify:track:4zmx3vEPgRPjRT2CszUsZo","title":"White Wedding","subtitle":"Billy Idol","duration":250760}]}}}}}}</script></head></html>"#;
        let tracks = parse_embed_playlist_html(html);
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].id, "28OaEH5Baa8RRloKvFGBWu");
        assert_eq!(tracks[0].title, "Young Turks");
        assert_eq!(tracks[0].artist, "Rod Stewart");
        assert_eq!(tracks[0].duration_secs, 302);
        assert_eq!(tracks[0].album, "GTA SA KDUST");
    }
}
