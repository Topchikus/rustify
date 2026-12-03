use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

use iced::widget::image::Handle;
use serde::Deserialize;
use tokio::io::AsyncReadExt;

pub const VIDEO_WIDTH: u32 = 480;
pub const VIDEO_HEIGHT: u32 = 270;

#[derive(Debug, Clone)]
pub struct MusicVideoInfo {
    pub track_key: String,
    pub matched_title: String,
    pub matched_artist: String,
    pub local_mp4: Option<PathBuf>,
    pub duration_secs: Option<f32>,
    pub youtube_search_url: String,
}

#[derive(Deserialize)]
struct ItunesSearchResponse {
    results: Vec<ItunesVideoItem>,
}

#[derive(Deserialize)]
struct ItunesVideoItem {
    #[serde(rename = "trackName", default)]
    track_name: String,
    #[serde(rename = "artistName", default)]
    artist_name: String,
    #[serde(rename = "previewUrl", default)]
    preview_url: Option<String>,
}

pub fn ffmpeg_path() -> Option<PathBuf> {
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let cand = dir.join("ffmpeg.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let winget_dir = PathBuf::from(local).join("Microsoft").join("WinGet").join("Packages");
        if let Ok(entries) = std::fs::read_dir(&winget_dir) {
            for ent in entries.flatten() {
                let name = ent.file_name().to_string_lossy().to_lowercase();
                if name.contains("ffmpeg") {
                    if let Ok(sub) = std::fs::read_dir(ent.path()) {
                        for inner in sub.flatten() {
                            let cand = inner.path().join("bin").join("ffmpeg.exe");
                            if cand.is_file() {
                                return Some(cand);
                            }
                        }
                    }
                }
            }
        }
    }
    let fallback = PathBuf::from(r"C:\ffmpeg\bin\ffmpeg.exe");
    if fallback.is_file() {
        return Some(fallback);
    }
    None
}

pub fn ffprobe_path() -> Option<PathBuf> {
    if let Some(ff) = ffmpeg_path() {
        let sibling = ff.with_file_name("ffprobe.exe");
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    None
}

pub async fn probe_video_duration(mp4: &std::path::Path) -> Option<f32> {
    let probe = ffprobe_path()?;
    let mut cmd = tokio::process::Command::new(probe);
    cmd.args([
        "-v",
        "error",
        "-show_entries",
        "format=duration",
        "-of",
        "default=noprint_wrappers=1:nokey=1",
    ])
    .arg(mp4)
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);

    let out = cmd.output().await.ok()?;
    let raw = String::from_utf8_lossy(&out.stdout);
    let secs: f32 = raw.trim().parse().ok()?;
    if secs.is_finite() && secs > 0.5 {
        Some(secs)
    } else {
        None
    }
}

pub fn compute_video_seek(pos_secs: f32, clip_dur: Option<f32>) -> f32 {
    let p = pos_secs.max(0.0);
    match clip_dur {
        Some(d) if d > 1.0 && d < 45.0 => p % d,
        Some(d) if d > 1.0 => p.min((d - 0.25).max(0.0)),
        _ => 0.0,
    }
}

fn video_cache_path(url: &str) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    url.hash(&mut hasher);
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("spotify-rust")
        .join("cache")
        .join("videos")
        .join(format!("{:016x}.mp4", hasher.finish()))
}

pub async fn fetch_music_video(
    artist: String,
    title: String,
    proxy_url: String,
) -> Result<MusicVideoInfo, String> {
    let clean_artist = artist.split(',').next().unwrap_or("").trim().to_string();
    let clean_title = title
        .split('(')
        .next()
        .unwrap_or(&title)
        .split(" - ")
        .next()
        .unwrap_or(&title)
        .trim()
        .to_string();
    let track_key = format!("{} - {}", artist, title);

    let mut yt = url::Url::parse("https://www.youtube.com/results")
        .unwrap_or_else(|_| url::Url::parse("https://www.youtube.com").unwrap());
    yt.query_pairs_mut().append_pair(
        "search_query",
        &format!("{clean_artist} {clean_title} official music video"),
    );
    let youtube_search_url = yt.to_string();

    let http = crate::api::build_http_client(&proxy_url)?;
    let mut url =
        url::Url::parse("https://itunes.apple.com/search").map_err(|e| e.to_string())?;
    url.query_pairs_mut()
        .append_pair("term", &format!("{clean_artist} {clean_title}"))
        .append_pair("entity", "musicVideo")
        .append_pair("limit", "5");

    let res = http
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Video lookup failed: {e}"))?;
    if !res.status().is_success() {
        return Ok(MusicVideoInfo {
            track_key,
            matched_title: title,
            matched_artist: artist,
            local_mp4: None,
            duration_secs: None,
            youtube_search_url,
        });
    }

    let parsed: ItunesSearchResponse = res.json().await.map_err(|e| e.to_string())?;
    let a_low = clean_artist.to_lowercase();
    let t_low = clean_title.to_lowercase();

    let matched = parsed.results.into_iter().find(|item| {
        let Some(prev) = item.preview_url.as_deref() else {
            return false;
        };
        if prev.is_empty() {
            return false;
        }
        let ia = item.artist_name.to_lowercase();
        let it = item.track_name.to_lowercase();
        let artist_ok = ia.contains(&a_low) || a_low.contains(&ia);
        let title_ok = it.contains(&t_low) || t_low.contains(&it);
        artist_ok && title_ok
    });

    let Some(item) = matched else {
        return Ok(MusicVideoInfo {
            track_key,
            matched_title: title,
            matched_artist: artist,
            local_mp4: None,
            duration_secs: None,
            youtube_search_url,
        });
    };

    let mut local_mp4 = None;
    if let Some(prev_url) = item.preview_url {
        if ffmpeg_path().is_some() {
            let cache_file = video_cache_path(&prev_url);
            if tokio::fs::metadata(&cache_file)
                .await
                .map(|m| m.len() > 10_000)
                .unwrap_or(false)
            {
                local_mp4 = Some(cache_file);
            } else if let Ok(vid_res) = http.get(&prev_url).send().await {
                if vid_res.status().is_success() {
                    if let Ok(bytes) = vid_res.bytes().await {
                        if let Some(parent) = cache_file.parent() {
                            let _ = tokio::fs::create_dir_all(parent).await;
                        }
                        if tokio::fs::write(&cache_file, &bytes).await.is_ok() {
                            local_mp4 = Some(cache_file);
                        }
                    }
                }
            }
        }
    }

    let duration_secs = if let Some(path) = &local_mp4 {
        probe_video_duration(path).await
    } else {
        None
    };

    Ok(MusicVideoInfo {
        track_key,
        matched_title: item.track_name,
        matched_artist: item.artist_name,
        local_mp4,
        duration_secs,
        youtube_search_url,
    })
}

pub fn decode_video_stream(
    mp4: PathBuf,
    start_secs: f32,
) -> impl iced::futures::Stream<Item = Handle> {
    iced::stream::channel(4, move |mut output| async move {
        use iced::futures::SinkExt;

        let Some(ffmpeg) = ffmpeg_path() else {
            return;
        };
        let ss_arg = format!("{:.2}", start_secs.max(0.0));
        let mut cmd = tokio::process::Command::new(ffmpeg);
        cmd.args([
            "-loglevel",
            "error",
            "-stream_loop",
            "-1",
            "-re",
            "-ss",
            &ss_arg,
            "-i",
        ])
        .arg(&mp4)
        .args([
            "-an",
            "-vf",
            &format!("fps=18,scale={VIDEO_WIDTH}:{VIDEO_HEIGHT}:flags=lanczos"),
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-",
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);

        let Ok(mut child) = cmd.spawn() else {
            return;
        };
        let Some(mut stdout) = child.stdout.take() else {
            return;
        };

        let frame_bytes = (VIDEO_WIDTH as usize) * (VIDEO_HEIGHT as usize) * 4;
        loop {
            let mut buf = vec![0u8; frame_bytes];
            if stdout.read_exact(&mut buf).await.is_err() {
                break;
            }
            let handle = Handle::from_rgba(VIDEO_WIDTH, VIDEO_HEIGHT, buf);
            if output.send(handle).await.is_err() {
                break;
            }
        }
    })
}
