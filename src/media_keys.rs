use std::ffi::c_void;
use std::time::Duration;

use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig};
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub enum SmtcCommand {
    Metadata {
        title: String,
        artist: String,
        album: String,
        cover_url: Option<String>,
        duration_secs: u32,
    },
    Playback {
        playing: bool,
        position_secs: f32,
    },
}

#[derive(Debug, Clone)]
pub enum MediaKeyAction {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    SeekSecs(f32),
}

#[derive(Clone)]
pub struct MediaKeysBridge {
    tx: mpsc::UnboundedSender<SmtcCommand>,
}

impl std::fmt::Debug for MediaKeysBridge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MediaKeysBridge").finish()
    }
}

impl MediaKeysBridge {
    pub fn start(
        hwnd_raw: usize,
        event_tx: mpsc::UnboundedSender<MediaKeyAction>,
    ) -> Option<Self> {
        let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<SmtcCommand>();

        std::thread::spawn(move || {
            let config = PlatformConfig {
                dbus_name: "rustify",
                display_name: "Rustify",
                hwnd: Some(hwnd_raw as *mut c_void),
            };

            let Ok(mut controls) = MediaControls::new(config) else {
                return;
            };

            let tx_clone = event_tx.clone();
            let _ = controls.attach(move |event: MediaControlEvent| {
                let action = match event {
                    MediaControlEvent::Play => Some(MediaKeyAction::Play),
                    MediaControlEvent::Pause => Some(MediaKeyAction::Pause),
                    MediaControlEvent::Toggle => Some(MediaKeyAction::Toggle),
                    MediaControlEvent::Next => Some(MediaKeyAction::Next),
                    MediaControlEvent::Previous => Some(MediaKeyAction::Previous),
                    MediaControlEvent::SetPosition(pos) => {
                        Some(MediaKeyAction::SeekSecs(pos.0.as_secs_f32()))
                    }
                    _ => None,
                };
                if let Some(a) = action {
                    let _ = tx_clone.send(a);
                }
            });

            while let Some(cmd) = cmd_rx.blocking_recv() {
                match cmd {
                    SmtcCommand::Metadata {
                        title,
                        artist,
                        album,
                        cover_url,
                        duration_secs,
                    } => {
                        let _ = controls.set_metadata(MediaMetadata {
                            title: Some(&title),
                            artist: Some(&artist),
                            album: Some(&album),
                            cover_url: cover_url.as_deref(),
                            duration: Some(Duration::from_secs(duration_secs as u64)),
                        });
                    }
                    SmtcCommand::Playback {
                        playing,
                        position_secs,
                    } => {
                        let pos = Some(MediaPosition(Duration::from_secs_f32(
                            position_secs.max(0.0),
                        )));
                        let state = if playing {
                            MediaPlayback::Playing { progress: pos }
                        } else {
                            MediaPlayback::Paused { progress: pos }
                        };
                        let _ = controls.set_playback(state);
                    }
                }
            }
        });

        Some(Self { tx: cmd_tx })
    }

    pub fn update_metadata(
        &self,
        title: String,
        artist: String,
        album: String,
        cover_url: Option<String>,
        duration_secs: u32,
    ) {
        let _ = self.tx.send(SmtcCommand::Metadata {
            title,
            artist,
            album,
            cover_url,
            duration_secs,
        });
    }

    pub fn update_playback(&self, playing: bool, position_secs: f32) {
        let _ = self.tx.send(SmtcCommand::Playback {
            playing,
            position_secs,
        });
    }
}
