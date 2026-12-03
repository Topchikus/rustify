#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod covers;
mod discord_rpc;
mod icons;
mod media_keys;
mod mix_dsp;
mod model;
mod player;
mod theme;
mod video;
mod views;

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use iced::keyboard::{self, key::Named, Key};
use iced::widget::image::Handle as ImageHandle;
use iced::widget::scrollable;
use iced::{Color, Subscription, Task, Theme};
use raw_window_handle::RawWindowHandle;
use tokio::sync::mpsc;

use api::AuthConfig;
use covers::LoadedCover;
use discord_rpc::{DiscordRpcClient, PresenceSnapshot};
use media_keys::{MediaKeyAction, MediaKeysBridge};
use mix_dsp::{MixDspEngine, MixDspParams};
use model::{
    fallback_mix_features, sample_playlists, smart_order_for_mix, AlbumSummary, ArtistSummary,
    CatalogSearchResult, HomeFilter, LibraryFilter, LyricsData, MixPreset, MixTransition,
    Playlist, RightPanel, Route, ShowSummary, Track, TrackMixFeatures, UserProfile,
};
use player::{AudioEngine, AudioUiEvent};
use theme::{
    FONT_TITLE_BOLD_BYTES, FONT_TITLE_EXTRABOLD_BYTES, FONT_UI, FONT_UI_BOLD_BYTES,
    FONT_UI_REGULAR_BYTES,
};
use video::MusicVideoInfo;

pub fn main() -> iced::Result {
    // Handle deep-link callback (rustify://callback?code=...) without launching a duplicate window
    if let Some(arg) = std::env::args().nth(1) {
        if arg.trim().to_ascii_lowercase().starts_with("rustify://") {
            let _ = api::forward_deep_link_to_running_app(&arg);
            return Ok(());
        }
    }
    iced::application("Rustify", App::update, App::view)
        .theme(|_| Theme::Dark)
        .antialiasing(true)
        .window(iced::window::Settings {
            size: iced::Size::new(1360.0, 840.0),
            decorations: false,
            icon: theme::load_window_icon(),
            ..Default::default()
        })
        .font(FONT_UI_REGULAR_BYTES)
        .font(FONT_UI_BOLD_BYTES)
        .font(FONT_TITLE_BOLD_BYTES)
        .font(FONT_TITLE_EXTRABOLD_BYTES)
        .default_font(FONT_UI)
        .subscription(App::subscription)
        .run_with(App::new)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteField {
    ClientId,
    SoloistKey,
    Proxy,
    LoginCallback,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackSource {
    Playlist(usize, usize),
    Mix(usize, usize),
    ExternalPlaylist(String, usize),
    Album(String, usize),
    ArtistTop(String, usize),
    Recent(usize),
    Search(usize),
}

pub struct App {
    pub playlists: Vec<Playlist>,
    pub daily_mixes: Vec<Playlist>,
    pub recommended_stations: Vec<Playlist>,
    pub featured_playlists: Vec<Playlist>,
    pub top_2026: Option<Playlist>,
    pub podcast_shows: Vec<ShowSummary>,
    pub pending_autoplay_pl: Option<usize>,
    pub top_artists: Vec<ArtistSummary>,
    pub followed_artists: Vec<ArtistSummary>,
    pub followed_artist_ids: HashSet<String>,
    pub saved_albums: Vec<AlbumSummary>,
    pub needs_follow_reauth: bool,
    pub recent_tracks: Vec<Track>,
    pub external_playlists: HashMap<String, Playlist>,
    pub artist_details: HashMap<String, (ArtistSummary, Vec<AlbumSummary>, Vec<Track>)>,
    pub album_details: HashMap<String, AlbumSummary>,
    pub user_profile: Option<UserProfile>,

    pub route: Route,
    pub history: Vec<Route>,
    pub forward_history: Vec<Route>,
    pub library_filter: LibraryFilter,
    pub library_search: String,
    pub home_filter: HomeFilter,
    pub sidebar_collapsed: bool,
    pub right_panel: RightPanel,
    pub search_query: String,
    pub search_seq: u64,
    pub search_result: CatalogSearchResult,
    pub search_error: Option<String>,
    pub is_searching: bool,
    pub lyrics: Option<LyricsData>,
    pub lyrics_loading: bool,
    pub lyrics_scroll_id: scrollable::Id,
    pub last_lyric_active: Option<usize>,
    pub lyric_reveal_t: f32,
    pub lyric_offset_secs: f32,
    pub lyrics_scroll_y: f32,

    // Video clips & Mix transitions
    pub video_info: Option<MusicVideoInfo>,
    pub video_loading: bool,
    pub video_frame: Option<ImageHandle>,
    pub video_seek_secs: f32,
    pub video_stream_gen: u64,
    pub video_anchor_pos: f32,
    pub video_anchor_at: Option<Instant>,
    pub mix_enabled: HashSet<String>,
    pub mix_transitions: HashMap<String, MixTransition>,
    pub editing_transition: Option<(String, usize, Track, Track)>,
    pub draft_transition: MixTransition,
    pub track_features: HashMap<String, TrackMixFeatures>,
    pub fetching_features: HashSet<String>,
    pub mix_active_progress: Option<(String, usize, f32)>,
    pub mix_in_curve: Option<(String, f32)>,
    pub mix_dsp: Option<MixDspEngine>,
    pub mix_standard_key: bool,

    // Hover, window chrome & animation state
    pub main_window_id: Option<iced::window::Id>,
    pub window_maximized: bool,
    pub last_titlebar_click: Option<Instant>,
    pub show_dev_settings: bool,
    pub setup_step: u8,
    pub setup_notice: Option<String>,
    pub hovered_track_row: Option<usize>,
    pub hovered_card_key: Option<String>,
    pub anim_tick: u64,
    pub last_tick_at: Option<Instant>,
    pub animated_accent: Color,
    pub route_anim_t: f32,
    pub lightbox_anim_t: f32,

    // Cover art & dynamic colors cache
    pub covers: HashMap<String, ImageHandle>,
    pub thumb_covers: HashMap<String, ImageHandle>,
    pub circle_covers: HashMap<String, ImageHandle>,
    pub banner_covers: HashMap<String, ImageHandle>,
    pub cover_accents: HashMap<String, Color>,
    pub loading_covers: HashSet<String>,

    // Auth & Audio state
    pub auth_config: AuthConfig,
    pub client_id_input: String,
    pub proxy_input: String,
    pub soloist_key_input: String,
    pub login_callback_input: String,
    pub pending_pkce_verifier: Option<String>,
    pub login_seq: u64,
    pub cover_lightbox: Option<(String, String, String)>,
    pub show_connect_modal: bool,
    pub auth_status: String,
    pub soloist_status: String,
    pub auth_error: Option<String>,
    pub playback_notice: Option<String>,
    pub is_connecting: bool,
    pub is_activating_audio: bool,
    pub engine: Option<AudioEngine>,
    pub media_keys: Option<MediaKeysBridge>,
    pub discord_rpc: Option<DiscordRpcClient>,
    media_key_rx: std::sync::Arc<tokio::sync::Mutex<Option<mpsc::UnboundedReceiver<MediaKeyAction>>>>,

    // Playback & crossfade state
    pub now_playing: Option<Track>,
    pub active_source: Option<TrackSource>,
    pub is_playing: bool,
    pub shuffle: bool,
    pub repeat_mode: u8,
    pub position_secs: f32,
    pub volume: f32,
    pub muted: bool,
    pub pre_mute_volume: f32,
    pub crossfade_secs: u8,
    pub crossfade_fade_in_rem: f32,
    pub crossfade_triggered_id: Option<String>,
    pub pending_seek_secs: Option<f32>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Navigate(Route),
    GoBack,
    GoForward,
    ToggleSidebar,
    SetLibraryFilter(LibraryFilter),
    LibrarySearchChanged(String),
    SetHomeFilter(HomeFilter),
    SetRightPanel(RightPanel),
    ToggleLyrics,
    LyricsLoaded(String, Result<LyricsData, String>),
    NudgeLyricOffset(f32),
    ToggleVideo,
    VideoLoaded(String, Result<MusicVideoInfo, String>),
    VideoFrame(ImageHandle),
    OpenVideoExternal,
    SearchChanged(String),
    DebouncedSearchTick(u64),
    SubmitSearch,
    SearchCompleted(Result<CatalogSearchResult, String>),
    OpenCategory(String),
    OpenExternalPlaylist(Playlist),
    OpenShowUrl(String),
    OpenArtist(String),
    OpenAlbum(String),
    ArtistLoaded(String, Result<(ArtistSummary, Vec<AlbumSummary>, Vec<Track>), String>),
    AlbumLoaded(String, Result<AlbumSummary, String>),
    ExternalPlaylistTracksLoaded(String, Result<Vec<Track>, String>),
    PlayFromSource(TrackSource),
    PlayPlaylistFromTop(usize),
    PlayMixFromTop(usize),
    PlayExternalPlaylistFromTop(String),
    PlayAlbumFromTop(String),
    PlayArtistFromTop(String),
    ToggleFollowArtist(String),
    FollowCompleted(String, bool, Result<(), String>),
    ArtistFollowChecked(String, bool),
    ToggleCollectionMix(String),
    OpenTransitionEditor(String, usize, Track, Track),
    SetTransitionPreset(MixPreset),
    CycleTransitionBars,
    CycleTransitionVolume,
    CycleTransitionEq,
    CycleTransitionFilter,
    CycleTransitionFx,
    CycleTransitionLoop,
    SetTransitionOutTrim(u16),
    SetTransitionInSkip(u16),
    ToggleKeyNotation,
    SaveTransition,
    PreviewTransition,
    SmartOrderMix(String),
    AutoConfigureAllMix(String),
    AudioFeaturesLoaded(HashMap<String, TrackMixFeatures>),
    TogglePlay,
    NextTrack,
    PrevTrack,
    ToggleShuffle,
    CycleRepeat,
    CycleCrossfade,
    Seek(f32),
    VolumeChanged(f32),
    ToggleMute,
    ToggleLikeCurrent,
    ToggleLikeAt(usize, usize),
    AnimTick,
    HoverTrack(Option<usize>),
    HoverCard(Option<String>),

    // Auth & API
    ToggleConnectModal,
    ToggleDevSettings,
    SetSetupStep(u8),
    SetLanguage(String),
    OpenSpotifyDashboard,
    CopyRedirectUri,
    ClientIdChanged(String),
    ProxyChanged(String),
    SoloistKeyChanged(String),
    PasteTo(PasteField),
    ApplyPasteTo(PasteField, Option<String>),
    OpenSignUp,
    OpenLogFile,
    OpenCoverLightbox(String, String, String),
    CloseCoverLightbox,
    OpenSoloistKeyPage,
    SaveAndStartSoloist,
    RetryConnection,
    SyncNow,
    StartLogin,
    CancelLogin,
    LoginCallbackInputChanged(String),
    SubmitManualCallback,
    AuthTokenReady(u64, Result<AuthConfig, String>),
    ActivateAudio,
    WebHydrated(Result<WebBundle, String>),
    BackgroundSynced(Result<WebBundle, String>),
    AudioReady(Result<Option<AudioEngine>, String>),
    PlaylistTracksLoaded(usize, Result<Vec<Track>, String>),

    // Cover art & System integration
    CoverLoaded(Result<LoadedCover, String>),
    WindowOpened(iced::window::Id),
    WindowHandleReady(Option<usize>),
    WindowDrag,
    WindowMinimize,
    WindowToggleMaximize,
    WindowClose,
    WindowResized(iced::window::Id),
    WindowMaximized(bool),
    MediaKey(MediaKeyAction),
    AudioEvent(AudioUiEvent),
    NoOp,
}

#[derive(Debug, Clone)]
pub struct WebBundle {
    pub config: AuthConfig,
    pub playlists: Vec<Playlist>,
    pub daily_mixes: Vec<Playlist>,
    pub recommended_stations: Vec<Playlist>,
    pub featured_playlists: Vec<Playlist>,
    pub top_2026: Option<Playlist>,
    pub shows: Vec<ShowSummary>,
    pub top_artists: Vec<ArtistSummary>,
    pub followed_artists: Vec<ArtistSummary>,
    pub followed_artist_ids: HashSet<String>,
    pub saved_albums: Vec<AlbumSummary>,
    pub needs_follow_reauth: bool,
    pub rate_limited: bool,
    pub profile: Option<UserProfile>,
    pub recent: Vec<Track>,
}

impl App {
    fn new() -> (Self, Task<Message>) {
        api::init_log();
        std::thread::spawn(api::register_url_protocol);
        let cfg = AuthConfig::load();
        api::app_log(&format!(
            "App::new: has_client={} has_refresh={} has_soloist={}",
            !cfg.client_id.trim().is_empty(),
            cfg.refresh_token.is_some(),
            !cfg.soloist_api_key.trim().is_empty()
        ));
        let client_id_input = cfg.client_id.clone();
        let proxy_input = cfg.proxy_url.clone();
        let soloist_key_input = cfg.soloist_api_key.clone();
        let crossfade_secs = cfg.crossfade_secs;
        let mix_enabled = cfg.mix_enabled.clone();
        let mix_transitions = cfg.mix_transitions.clone();
        let has_saved_session = cfg.refresh_token.is_some() && !cfg.client_id.is_empty();
        let playlists = sample_playlists();
        let has_saved_track = cfg.last_track.is_some();
        let initial_track = cfg
            .last_track
            .clone()
            .or_else(|| playlists.first().and_then(|p| p.tracks.first()).cloned());

        let mut tasks = Vec::new();
        if has_saved_session {
            tasks.push(Task::perform(hydrate_web_api(cfg.clone()), Message::WebHydrated));
        }
        let has_soloist_key = !cfg.soloist_api_key.trim().is_empty();
        let mut starting_audio = false;
        if has_soloist_key {
            starting_audio = true;
            let key = cfg.soloist_api_key.clone();
            let proxy = cfg.proxy_url.clone();
            let tok = cfg.access_token.clone();
            tasks.push(Task::perform(
                async move { AudioEngine::start(key, proxy, tok).await.map(Some) },
                Message::AudioReady,
            ));
        }

        (
            Self {
                playlists,
                daily_mixes: Vec::new(),
                recommended_stations: Vec::new(),
                featured_playlists: Vec::new(),
                top_2026: None,
                podcast_shows: Vec::new(),
                pending_autoplay_pl: None,
                top_artists: Vec::new(),
                followed_artists: Vec::new(),
                followed_artist_ids: HashSet::new(),
                saved_albums: Vec::new(),
                needs_follow_reauth: false,
                recent_tracks: Vec::new(),
                external_playlists: HashMap::new(),
                artist_details: HashMap::new(),
                album_details: HashMap::new(),
                user_profile: None,
                route: Route::Home,
                history: Vec::new(),
                forward_history: Vec::new(),
                library_filter: LibraryFilter::All,
                library_search: String::new(),
                home_filter: HomeFilter::All,
                sidebar_collapsed: false,
                right_panel: RightPanel::NowPlaying,
                search_query: String::new(),
                search_seq: 0,
                search_result: CatalogSearchResult::default(),
                search_error: None,
                is_searching: false,
                lyrics: None,
                lyrics_loading: false,
                lyrics_scroll_id: scrollable::Id::unique(),
                last_lyric_active: None,
                lyric_reveal_t: 1.0,
                lyric_offset_secs: 0.0,
                lyrics_scroll_y: 0.0,
                video_info: None,
                video_loading: false,
                video_frame: None,
                video_seek_secs: 0.0,
                video_stream_gen: 0,
                video_anchor_pos: 0.0,
                video_anchor_at: None,
                mix_enabled,
                mix_transitions,
                editing_transition: None,
                draft_transition: MixTransition::default(),
                track_features: HashMap::new(),
                fetching_features: HashSet::new(),
                mix_active_progress: None,
                mix_in_curve: None,
                mix_dsp: Some(MixDspEngine::start()),
                mix_standard_key: false,
                main_window_id: None,
                window_maximized: false,
                last_titlebar_click: None,
                show_dev_settings: client_id_input.trim().is_empty(),
                setup_step: if client_id_input.trim().is_empty() {
                    0
                } else if !has_saved_session && cfg.access_token.is_none() {
                    1
                } else if !has_soloist_key {
                    2
                } else {
                    0
                },
                setup_notice: None,
                hovered_track_row: None,
                hovered_card_key: None,
                anim_tick: 0,
                last_tick_at: None,
                animated_accent: theme::SpotifyPalette::HOME_HEADER_ACCENT,
                route_anim_t: 0.0,
                lightbox_anim_t: 1.0,
                covers: HashMap::new(),
                thumb_covers: HashMap::new(),
                circle_covers: HashMap::new(),
                banner_covers: HashMap::new(),
                cover_accents: HashMap::new(),
                loading_covers: HashSet::new(),
                auth_config: cfg.clone(),
                client_id_input,
                proxy_input,
                soloist_key_input,
                login_callback_input: String::new(),
                pending_pkce_verifier: None,
                login_seq: 0,
                cover_lightbox: None,
                show_connect_modal: !has_saved_session && cfg.access_token.is_none(),
                auth_status: if has_saved_session {
                    if cfg.language == "en" {
                        "Connecting...".into()
                    } else {
                        "Подключение...".into()
                    }
                } else if cfg.language == "en" {
                    "Sign in".into()
                } else {
                    "Войти".into()
                },
                soloist_status: if has_soloist_key {
                    if cfg.language == "en" {
                        "Starting Soloist...".into()
                    } else {
                        "Запуск Soloist...".into()
                    }
                } else if cfg.language == "en" {
                    "Soloist API Key needed".into()
                } else {
                    "Нужен Soloist API Key".into()
                },
                auth_error: None,
                playback_notice: if has_soloist_key {
                    None
                } else {
                    Some("Настройте звук Spotify Soloist (одноразовый API-ключ без браузера)".into())
                },
                is_connecting: has_saved_session,
                is_activating_audio: starting_audio,
                engine: None,
                media_keys: None,
                discord_rpc: Some(DiscordRpcClient::start()),
                media_key_rx: std::sync::Arc::new(tokio::sync::Mutex::new(None)),
                now_playing: initial_track,
                active_source: if has_saved_track {
                    None
                } else {
                    Some(TrackSource::Playlist(0, 0))
                },
                is_playing: false,
                shuffle: false,
                repeat_mode: 0,
                position_secs: 0.0,
                volume: 75.0,
                muted: false,
                pre_mute_volume: 75.0,
                crossfade_secs,
                crossfade_fade_in_rem: 0.0,
                crossfade_triggered_id: None,
                pending_seek_secs: None,
            },
            Task::batch(tasks),
        )
    }

    pub fn target_accent(&self) -> Color {
        match &self.route {
            Route::Playlist(idx) => self
                .playlists
                .get(*idx)
                .map(|p| p.accent)
                .unwrap_or(self.animated_accent),
            Route::Mix(idx) => self
                .daily_mixes
                .get(*idx)
                .map(|p| p.accent)
                .unwrap_or(self.animated_accent),
            Route::ExternalPlaylist(id) => self
                .external_playlists
                .get(id)
                .map(|p| p.accent)
                .unwrap_or(self.animated_accent),
            Route::Album(id) => self
                .album_details
                .get(id)
                .map(|a| a.accent)
                .unwrap_or(self.animated_accent),
            Route::Artist(id) => self
                .artist_details
                .get(id)
                .and_then(|(a, _, _)| {
                    a.image_url
                        .as_ref()
                        .and_then(|u| self.cover_accents.get(u).copied())
                })
                .unwrap_or(Color::from_rgb(48.0 / 255.0, 56.0 / 255.0, 74.0 / 255.0)),
            Route::Lyrics | Route::Video => self
                .now_playing
                .as_ref()
                .and_then(|t| {
                    t.cover_url
                        .as_ref()
                        .and_then(|u| self.cover_accents.get(u).copied())
                })
                .unwrap_or(Color::from_rgb(66.0 / 255.0, 48.0 / 255.0, 96.0 / 255.0)),
            Route::Home | Route::ForYou | Route::Search => self
                .now_playing
                .as_ref()
                .and_then(|t| {
                    t.cover_url
                        .as_ref()
                        .and_then(|u| self.cover_accents.get(u).copied())
                })
                .unwrap_or(Color::from_rgb(30.0 / 255.0, 52.0 / 255.0, 68.0 / 255.0)),
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            iced::window::open_events().map(Message::WindowOpened),
            iced::window::resize_events().map(|(id, _)| Message::WindowResized(id)),
            keyboard::on_key_press(|key, _mods| match key {
                Key::Named(Named::MediaPlayPause) => Some(Message::TogglePlay),
                Key::Named(Named::MediaTrackNext) => Some(Message::NextTrack),
                Key::Named(Named::MediaTrackPrevious) => Some(Message::PrevTrack),
                Key::Named(Named::Escape) => Some(Message::CloseCoverLightbox),
                _ => None,
            }),
        ];

        let tgt = self.target_accent();
        let accent_lerping = (tgt.r - self.animated_accent.r).abs() > 0.004
            || (tgt.g - self.animated_accent.g).abs() > 0.004
            || (tgt.b - self.animated_accent.b).abs() > 0.004;

        if self.is_playing
            || self.is_searching
            || self.is_connecting
            || self.is_activating_audio
            || accent_lerping
            || self.crossfade_fade_in_rem > 0.0
            || self.lyric_reveal_t < 0.999
            || self.route_anim_t < 0.999
            || self.lightbox_anim_t < 0.999
            || self.cover_lightbox.is_some()
        {
            let interval_ms = if self.route_anim_t < 0.999
                || self.lightbox_anim_t < 0.999
                || self.cover_lightbox.is_some()
                || ((self.route == Route::Lyrics || self.route == Route::Video) && self.is_playing)
            {
                16
            } else {
                26
            };
            subs.push(iced::time::every(Duration::from_millis(interval_ms)).map(|_| Message::AnimTick));
        }

        if self.auth_config.refresh_token.is_some() {
            subs.push(iced::time::every(Duration::from_secs(600)).map(|_| Message::SyncNow));
        }

        if self.route == Route::Video && self.is_playing {
            if let Some(mp4) = self.video_info.as_ref().and_then(|v| v.local_mp4.clone()) {
                let id_key = format!("{}#{}", mp4.to_string_lossy(), self.video_stream_gen);
                let seek = self.video_seek_secs;
                subs.push(
                    Subscription::run_with_id(id_key, video::decode_video_stream(mp4, seek))
                        .map(Message::VideoFrame),
                );
            }
        }

        if let Some(engine) = &self.engine {
            let eng = engine.clone();
            subs.push(Subscription::run_with_id(
                "audio-events",
                iced::stream::channel(32, move |mut output| async move {
                    use iced::futures::SinkExt;
                    let mut rx = eng.events();
                    loop {
                        match rx.recv().await {
                            Ok(ev) => {
                                let _ = output.send(Message::AudioEvent(ev)).await;
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        }
                    }
                }),
            ));
        }

        if self.media_keys.is_some() {
            let rx_holder = self.media_key_rx.clone();
            subs.push(Subscription::run_with_id(
                "media-keys",
                iced::stream::channel(16, move |mut output| async move {
                    use iced::futures::SinkExt;
                    let rx_opt = { rx_holder.lock().await.take() };
                    if let Some(mut rx) = rx_opt {
                        while let Some(action) = rx.recv().await {
                            let _ = output.send(Message::MediaKey(action)).await;
                        }
                    } else {
                        std::future::pending::<()>().await;
                    }
                }),
            ));
        }

        Subscription::batch(subs)
    }

    fn queue_cover(&mut self, url: Option<&str>, tasks: &mut Vec<Task<Message>>) {
        let Some(u) = url else { return };
        if u.is_empty() || self.covers.contains_key(u) || self.loading_covers.contains(u) {
            return;
        }
        self.loading_covers.insert(u.to_string());
        let owned = u.to_string();
        let proxy = self.auth_config.proxy_url.clone();
        tasks.push(Task::perform(
            covers::load_cover(owned, proxy),
            Message::CoverLoaded,
        ));
    }

    fn enqueue_visible_covers(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        let mut urls: Vec<String> = Vec::new();

        for pl in &self.playlists {
            if let Some(u) = &pl.image_url {
                urls.push(u.clone());
            }
        }
        for pl in &self.daily_mixes {
            if let Some(u) = &pl.image_url {
                urls.push(u.clone());
            }
        }
        for al in &self.saved_albums {
            if let Some(u) = &al.image_url {
                urls.push(u.clone());
            }
        }
        for ar in &self.top_artists {
            if let Some(u) = &ar.image_url {
                urls.push(u.clone());
            }
        }
        for ar in &self.followed_artists {
            if let Some(u) = &ar.image_url {
                urls.push(u.clone());
            }
        }
        for st in &self.recommended_stations {
            if let Some(u) = &st.image_url {
                urls.push(u.clone());
            }
        }
        for fp in &self.featured_playlists {
            if let Some(u) = &fp.image_url {
                urls.push(u.clone());
            }
        }
        for sh in &self.podcast_shows {
            if let Some(u) = &sh.image_url {
                urls.push(u.clone());
            }
        }
        if let Some(u) = self.top_2026.as_ref().and_then(|p| p.image_url.as_ref()) {
            urls.push(u.clone());
        }
        for tr in &self.recent_tracks {
            if let Some(u) = &tr.cover_url {
                urls.push(u.clone());
            }
        }
        match &self.route {
            Route::Playlist(idx) => {
                if let Some(pl) = self.playlists.get(*idx) {
                    for tr in pl.tracks.iter().take(60) {
                        if let Some(u) = &tr.cover_url {
                            urls.push(u.clone());
                        }
                    }
                }
            }
            Route::Mix(idx) => {
                if let Some(pl) = self.daily_mixes.get(*idx) {
                    for tr in pl.tracks.iter().take(60) {
                        if let Some(u) = &tr.cover_url {
                            urls.push(u.clone());
                        }
                    }
                }
            }
            Route::ExternalPlaylist(id) => {
                if let Some(pl) = self.external_playlists.get(id) {
                    if let Some(u) = &pl.image_url {
                        urls.push(u.clone());
                    }
                    for tr in pl.tracks.iter().take(60) {
                        if let Some(u) = &tr.cover_url {
                            urls.push(u.clone());
                        }
                    }
                }
            }
            Route::Artist(id) => {
                if let Some((ar, albums, top_tracks)) = self.artist_details.get(id) {
                    if let Some(u) = &ar.image_url {
                        urls.push(u.clone());
                    }
                    for al in albums {
                        if let Some(u) = &al.image_url {
                            urls.push(u.clone());
                        }
                    }
                    for tr in top_tracks {
                        if let Some(u) = &tr.cover_url {
                            urls.push(u.clone());
                        }
                    }
                }
            }
            Route::Album(id) => {
                if let Some(al) = self.album_details.get(id) {
                    if let Some(u) = &al.image_url {
                        urls.push(u.clone());
                    }
                    for tr in al.tracks.iter().take(60) {
                        if let Some(u) = &tr.cover_url {
                            urls.push(u.clone());
                        }
                    }
                }
            }
            Route::Search => {
                for tr in &self.search_result.tracks {
                    if let Some(u) = &tr.cover_url {
                        urls.push(u.clone());
                    }
                }
                for ar in &self.search_result.artists {
                    if let Some(u) = &ar.image_url {
                        urls.push(u.clone());
                    }
                }
                for al in &self.search_result.albums {
                    if let Some(u) = &al.image_url {
                        urls.push(u.clone());
                    }
                }
                for pl in &self.search_result.playlists {
                    if let Some(u) = &pl.image_url {
                        urls.push(u.clone());
                    }
                }
            }
            Route::Home | Route::ForYou | Route::Lyrics | Route::Video => {}
        }

        if let Some(u) = self.user_profile.as_ref().and_then(|p| p.avatar_url.as_ref()) {
            urls.push(u.clone());
        }
        if let Some(u) = self.now_playing.as_ref().and_then(|t| t.cover_url.as_ref()) {
            urls.push(u.clone());
        }

        for u in urls {
            self.queue_cover(Some(&u), &mut tasks);
        }
        Task::batch(tasks)
    }

    fn sync_smtc_metadata(&self) {
        if let (Some(mk), Some(tr)) = (&self.media_keys, &self.now_playing) {
            mk.update_metadata(
                tr.title.clone(),
                tr.artist.clone(),
                tr.album.clone(),
                tr.cover_url.clone(),
                tr.duration_secs,
            );
            mk.update_playback(self.is_playing, self.position_secs);
        }
    }

    fn track_for_source(&self, src: &TrackSource) -> Option<Track> {
        match src {
            TrackSource::Playlist(pl_idx, tr_idx) => self
                .playlists
                .get(*pl_idx)
                .and_then(|p| p.tracks.get(*tr_idx))
                .cloned(),
            TrackSource::Mix(mix_idx, tr_idx) => self
                .daily_mixes
                .get(*mix_idx)
                .and_then(|p| p.tracks.get(*tr_idx))
                .cloned(),
            TrackSource::ExternalPlaylist(id, tr_idx) => self
                .external_playlists
                .get(id)
                .and_then(|p| p.tracks.get(*tr_idx))
                .cloned(),
            TrackSource::Album(id, tr_idx) => self
                .album_details
                .get(id)
                .and_then(|al| al.tracks.get(*tr_idx))
                .cloned(),
            TrackSource::ArtistTop(id, tr_idx) => self
                .artist_details
                .get(id)
                .and_then(|(_, _, tracks)| tracks.get(*tr_idx))
                .cloned(),
            TrackSource::Recent(idx) => self.recent_tracks.get(*idx).cloned(),
            TrackSource::Search(idx) => self.search_result.tracks.get(*idx).cloned(),
        }
    }

    pub fn active_track_list(&self) -> Option<(&str, &[Track], usize)> {
        match &self.active_source {
            Some(TrackSource::Playlist(pl_idx, tr_idx)) => self
                .playlists
                .get(*pl_idx)
                .map(|p| (p.name.as_str(), p.tracks.as_slice(), *tr_idx)),
            Some(TrackSource::Mix(mix_idx, tr_idx)) => self
                .daily_mixes
                .get(*mix_idx)
                .map(|p| (p.name.as_str(), p.tracks.as_slice(), *tr_idx)),
            Some(TrackSource::ExternalPlaylist(id, tr_idx)) => self
                .external_playlists
                .get(id)
                .map(|p| (p.name.as_str(), p.tracks.as_slice(), *tr_idx)),
            Some(TrackSource::Album(id, tr_idx)) => self
                .album_details
                .get(id)
                .map(|a| (a.name.as_str(), a.tracks.as_slice(), *tr_idx)),
            Some(TrackSource::ArtistTop(id, tr_idx)) => self
                .artist_details
                .get(id)
                .map(|(a, _, t)| (a.name.as_str(), t.as_slice(), *tr_idx)),
            Some(TrackSource::Recent(idx)) => Some(("Недавние", self.recent_tracks.as_slice(), *idx)),
            Some(TrackSource::Search(idx)) => Some(("Результаты поиска", self.search_result.tracks.as_slice(), *idx)),
            None => None,
        }
    }

    pub fn mix_stats(&self, tr: &Track) -> TrackMixFeatures {
        self.track_features
            .get(&tr.id)
            .cloned()
            .unwrap_or_else(|| fallback_mix_features(tr))
    }

    fn collection_tracks_clone(&self, cid: &str) -> Option<Vec<Track>> {
        if let Some(m) = self.daily_mixes.iter().find(|p| p.id == cid) {
            return Some(m.tracks.clone());
        }
        if let Some(p) = self.playlists.iter().find(|p| p.id == cid) {
            return Some(p.tracks.clone());
        }
        if let Some(p) = self.external_playlists.get(cid) {
            return Some(p.tracks.clone());
        }
        if let Some(aid) = cid.strip_prefix("artist:") {
            return self.artist_details.get(aid).map(|(_, _, t)| t.clone());
        }
        if let Some(alid) = cid.strip_prefix("album:") {
            return self.album_details.get(alid).map(|a| a.tracks.clone());
        }
        None
    }

    fn collection_tracks_mut(&mut self, cid: &str) -> Option<&mut Vec<Track>> {
        if let Some(pos) = self.daily_mixes.iter().position(|p| p.id == cid) {
            return self.daily_mixes.get_mut(pos).map(|p| &mut p.tracks);
        }
        if let Some(pos) = self.playlists.iter().position(|p| p.id == cid) {
            return self.playlists.get_mut(pos).map(|p| &mut p.tracks);
        }
        if let Some(p) = self.external_playlists.get_mut(cid) {
            return Some(&mut p.tracks);
        }
        if let Some(aid) = cid.strip_prefix("artist:") {
            return self.artist_details.get_mut(aid).map(|(_, _, t)| t);
        }
        if let Some(alid) = cid.strip_prefix("album:") {
            return self.album_details.get_mut(alid).map(|a| &mut a.tracks);
        }
        None
    }

    fn enqueue_features_for_tracks(&mut self, tracks: &[Track]) -> Task<Message> {
        let mut needed = Vec::new();
        for tr in tracks {
            if !tr.id.is_empty()
                && !self.track_features.contains_key(&tr.id)
                && !self.fetching_features.contains(&tr.id)
                && self.fetching_features.insert(tr.id.clone())
            {
                needed.push(tr.id.clone());
                if needed.len() >= 80 {
                    break;
                }
            }
        }
        if needed.is_empty() {
            return Task::none();
        }
        let proxy = self.auth_config.proxy_url.clone();
        Task::perform(
            async move { api::fetch_audio_features(&needed, &proxy).await },
            Message::AudioFeaturesLoaded,
        )
    }

    fn current_mix_transition(&self) -> Option<(String, usize, MixTransition)> {
        let (cid, tr_idx, next_exists) = match &self.active_source {
            Some(TrackSource::Playlist(p_idx, tr_idx)) => {
                let p = self.playlists.get(*p_idx)?;
                (p.id.clone(), *tr_idx, *tr_idx + 1 < p.tracks.len())
            }
            Some(TrackSource::Mix(m_idx, tr_idx)) => {
                let m = self.daily_mixes.get(*m_idx)?;
                (m.id.clone(), *tr_idx, *tr_idx + 1 < m.tracks.len())
            }
            Some(TrackSource::ExternalPlaylist(id, tr_idx)) => {
                let p = self.external_playlists.get(id)?;
                (p.id.clone(), *tr_idx, *tr_idx + 1 < p.tracks.len())
            }
            Some(TrackSource::ArtistTop(id, tr_idx)) => {
                let (_, _, t) = self.artist_details.get(id)?;
                (format!("artist:{id}"), *tr_idx, *tr_idx + 1 < t.len())
            }
            Some(TrackSource::Album(id, tr_idx)) => {
                let al = self.album_details.get(id)?;
                (format!("album:{id}"), *tr_idx, *tr_idx + 1 < al.tracks.len())
            }
            _ => return None,
        };
        if !next_exists || !self.mix_enabled.contains(&cid) {
            return None;
        }
        let key = format!("{cid}:{tr_idx}");
        let trans = self.mix_transitions.get(&key).cloned().unwrap_or_default();
        Some((cid, tr_idx, trans))
    }

    fn incoming_mix_transition(&self) -> Option<(String, usize, MixTransition)> {
        let (cid, tr_idx) = match &self.active_source {
            Some(TrackSource::Playlist(p_idx, tr_idx)) => (self.playlists.get(*p_idx)?.id.clone(), *tr_idx),
            Some(TrackSource::Mix(m_idx, tr_idx)) => (self.daily_mixes.get(*m_idx)?.id.clone(), *tr_idx),
            Some(TrackSource::ExternalPlaylist(id, tr_idx)) => {
                (self.external_playlists.get(id)?.id.clone(), *tr_idx)
            }
            _ => return None,
        };
        if tr_idx == 0 || !self.mix_enabled.contains(&cid) {
            return None;
        }
        let prev_idx = tr_idx - 1;
        let key = format!("{cid}:{prev_idx}");
        let trans = self.mix_transitions.get(&key).cloned().unwrap_or_default();
        Some((cid, prev_idx, trans))
    }

    pub fn is_en(&self) -> bool {
        self.auth_config.language == "en"
    }

    pub fn tr<'a>(&self, ru: &'a str, en: &'a str) -> &'a str {
        if self.is_en() {
            en
        } else {
            ru
        }
    }

    /// Compensate audio output + frame paint latency so highlights hit on the beat
    pub fn lyric_pos(&self) -> f32 {
        (self.position_secs + self.lyric_offset_secs + 0.18).max(0.0)
    }

    fn sync_discord_rpc(&self) {
        let Some(rpc) = &self.discord_rpc else {
            return;
        };
        let app_id = discord_rpc::embedded_app_id().to_string();
        let current_lyric = if self.is_playing {
            self.lyrics.as_ref().and_then(|lyr| {
                let idx = lyr.active_index(self.lyric_pos())?;
                let txt = lyr.lines.get(idx)?.text.trim();
                if txt.is_empty() || txt == "♪" {
                    None
                } else {
                    Some(txt.to_string())
                }
            })
        } else {
            None
        };
        let snap = self.now_playing.as_ref().map(|tr| PresenceSnapshot {
            app_id,
            title: tr.title.clone(),
            artist: tr.artist.clone(),
            album: tr.album.clone(),
            cover_url: tr.cover_url.clone(),
            current_lyric,
            is_playing: self.is_playing,
            position_secs: self.position_secs.max(0.0) as u64,
            duration_secs: tr.duration_secs as u64,
        });
        rpc.update(snap);
    }

    fn compute_lyrics_scroll_target(&self) -> f32 {
        let Some(lyr) = &self.lyrics else {
            return 0.0;
        };
        let Some(idx) = lyr.scroll_index(self.lyric_pos()) else {
            return 0.0;
        };
        let visible_lines = 13.0_f32;
        let max_scroll_lines = (lyr.lines.len() as f32 - visible_lines).max(1.0);
        ((idx as f32 - visible_lines * 0.30) / max_scroll_lines).clamp(0.0, 1.0)
    }

    fn resync_video_stream(&mut self) {
        let clip_dur = self.video_info.as_ref().and_then(|v| v.duration_secs);
        self.video_seek_secs = video::compute_video_seek(self.position_secs, clip_dur);
        self.video_anchor_pos = self.position_secs;
        self.video_anchor_at = Some(Instant::now());
        self.video_stream_gen = self.video_stream_gen.wrapping_add(1);
    }

    fn enqueue_lyrics_for_current(&mut self) -> Task<Message> {
        let Some(tr) = &self.now_playing else {
            self.lyrics = None;
            self.lyrics_loading = false;
            return Task::none();
        };
        if tr.title.is_empty() {
            return Task::none();
        }
        let key = format!("{}|{}", tr.artist, tr.title);
        if self.lyrics.as_ref().is_some_and(|l| l.track_key == key) {
            return Task::none();
        }
        self.lyrics = None;
        self.lyrics_loading = true;
        self.last_lyric_active = None;
        let artist = tr.artist.clone();
        let title = tr.title.clone();
        let album = tr.album.clone();
        let dur = tr.duration_secs;
        let proxy = self.auth_config.proxy_url.clone();
        Task::perform(
            async move { api::fetch_lyrics(&artist, &title, &album, dur, &proxy).await },
            move |res| Message::LyricsLoaded(key.clone(), res),
        )
    }

    fn enqueue_video_for_current(&mut self) -> Task<Message> {
        let Some(tr) = &self.now_playing else {
            self.video_info = None;
            self.video_frame = None;
            self.video_loading = false;
            return Task::none();
        };
        if tr.title.is_empty() {
            return Task::none();
        }
        let key = format!("{} - {}", tr.artist, tr.title);
        if self.video_info.as_ref().is_some_and(|v| v.track_key == key) {
            return Task::none();
        }
        self.video_info = None;
        self.video_frame = None;
        self.video_loading = true;
        let artist = tr.artist.clone();
        let title = tr.title.clone();
        let proxy = self.auth_config.proxy_url.clone();
        Task::perform(
            async move { video::fetch_music_video(artist, title, proxy).await },
            move |res| Message::VideoLoaded(key.clone(), res),
        )
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Navigate(next) => {
                self.show_connect_modal = false;
                self.hovered_track_row = None;
                if self.route != next {
                    self.history.push(self.route.clone());
                    self.forward_history.clear();
                    self.route = next.clone();
                    self.route_anim_t = 0.0;
                }
                let mut tasks = vec![self.enqueue_visible_covers()];
                match &next {
                    Route::Playlist(idx) => {
                        if let Some(pl) = self.playlists.get(*idx) {
                            let mix_on = self.mix_enabled.contains(&pl.id);
                            let tracks_copy = if mix_on && !pl.tracks.is_empty() {
                                Some(pl.tracks.clone())
                            } else {
                                None
                            };
                            if pl.tracks.is_empty() && !pl.id.starts_with("mix:") && pl.id != "liked" {
                                if let Some(token) = self.auth_config.access_token.clone() {
                                    let pl_id = pl.id.clone();
                                    let title_hint = pl.name.clone();
                                    let proxy = self.auth_config.proxy_url.clone();
                                    let pl_idx = *idx;
                                    tasks.push(Task::perform(
                                        load_any_playlist_tracks(token, proxy, pl_id, title_hint),
                                        move |res| Message::PlaylistTracksLoaded(pl_idx, res),
                                    ));
                                }
                            } else if let Some(tc) = tracks_copy {
                                tasks.push(self.enqueue_features_for_tracks(&tc));
                            }
                        }
                    }
                    Route::Mix(idx) => {
                        if let Some(tracks_copy) = self.daily_mixes.get(*idx).map(|m| m.tracks.clone()) {
                            tasks.push(self.enqueue_features_for_tracks(&tracks_copy));
                        }
                    }
                    Route::ExternalPlaylist(id) => {
                        if self.mix_enabled.contains(id) {
                            if let Some(tc) = self.external_playlists.get(id).map(|p| p.tracks.clone()) {
                                tasks.push(self.enqueue_features_for_tracks(&tc));
                            }
                        }
                    }
                    _ => {}
                }
                return Task::batch(tasks);
            }
            Message::GoBack => {
                self.show_connect_modal = false;
                self.hovered_track_row = None;
                if let Some(prev) = self.history.pop() {
                    self.forward_history.push(self.route.clone());
                    self.route = prev;
                    self.route_anim_t = 0.0;
                    return self.enqueue_visible_covers();
                }
            }
            Message::GoForward => {
                self.show_connect_modal = false;
                self.hovered_track_row = None;
                if let Some(next) = self.forward_history.pop() {
                    self.history.push(self.route.clone());
                    self.route = next;
                    self.route_anim_t = 0.0;
                    return self.enqueue_visible_covers();
                }
            }
            Message::ToggleSidebar => {
                self.sidebar_collapsed = !self.sidebar_collapsed;
            }
            Message::SetLibraryFilter(filter) => {
                self.library_filter = if self.library_filter == filter {
                    LibraryFilter::All
                } else {
                    filter
                };
            }
            Message::LibrarySearchChanged(q) => {
                self.library_search = q;
            }
            Message::SetHomeFilter(filter) => {
                self.home_filter = filter;
            }
            Message::SetRightPanel(panel) => {
                self.right_panel = if self.right_panel == panel {
                    RightPanel::None
                } else {
                    panel
                };
            }
            Message::ToggleLyrics => {
                if self.route == Route::Lyrics {
                    return self.update(Message::GoBack);
                }
                let nav = self.update(Message::Navigate(Route::Lyrics));
                let lyr = self.enqueue_lyrics_for_current();
                let target = self.compute_lyrics_scroll_target();
                self.lyrics_scroll_y = target;
                let snap = scrollable::snap_to(
                    self.lyrics_scroll_id.clone(),
                    scrollable::RelativeOffset { x: 0.0, y: target },
                );
                return Task::batch([nav, lyr, snap]);
            }
            Message::LyricsLoaded(key, res) => {
                let matches_current = self
                    .now_playing
                    .as_ref()
                    .is_some_and(|t| format!("{}|{}", t.artist, t.title) == key);
                if matches_current {
                    self.lyrics_loading = false;
                    self.lyrics = res.ok();
                    self.sync_discord_rpc();
                    let target = self.compute_lyrics_scroll_target();
                    self.lyrics_scroll_y = target;
                    if self.route == Route::Lyrics {
                        return scrollable::snap_to(
                            self.lyrics_scroll_id.clone(),
                            scrollable::RelativeOffset { x: 0.0, y: target },
                        );
                    }
                }
            }
            Message::NudgeLyricOffset(delta) => {
                if delta == 0.0 {
                    self.lyric_offset_secs = 0.0;
                } else {
                    self.lyric_offset_secs = (self.lyric_offset_secs + delta).clamp(-15.0, 15.0);
                }
                self.sync_discord_rpc();
            }
            Message::ToggleVideo => {
                if self.route == Route::Video {
                    return self.update(Message::GoBack);
                }
                let nav = self.update(Message::Navigate(Route::Video));
                let vid = self.enqueue_video_for_current();
                let lyr = self.enqueue_lyrics_for_current();
                self.resync_video_stream();
                return Task::batch([nav, vid, lyr]);
            }
            Message::VideoLoaded(key, res) => {
                let matches_current = self
                    .now_playing
                    .as_ref()
                    .is_some_and(|t| format!("{} - {}", t.artist, t.title) == key);
                if matches_current {
                    self.video_loading = false;
                    self.video_info = res.ok();
                    self.resync_video_stream();
                }
            }
            Message::VideoFrame(frame) => {
                self.video_frame = Some(frame);
            }
            Message::OpenVideoExternal => {
                if let Some(info) = &self.video_info {
                    let _ = open::that(&info.youtube_search_url);
                } else if let Some(tr) = &self.now_playing {
                    let q = format!("{} {} official music video", tr.artist, tr.title);
                    if let Ok(mut yt) = url::Url::parse("https://www.youtube.com/results") {
                        yt.query_pairs_mut().append_pair("search_query", &q);
                        let _ = open::that(yt.as_str());
                    }
                }
            }
            Message::SearchChanged(q) => {
                self.search_query = q.clone();
                self.show_connect_modal = false;
                if self.route != Route::Search {
                    self.history.push(self.route.clone());
                    self.route = Route::Search;
                    self.route_anim_t = 0.0;
                }
                self.search_seq = self.search_seq.wrapping_add(1);
                let seq = self.search_seq;
                if q.trim().is_empty() {
                    self.is_searching = false;
                    self.search_result = CatalogSearchResult::default();
                    return Task::none();
                }
                return Task::perform(
                    async move {
                        tokio::time::sleep(Duration::from_millis(280)).await;
                        seq
                    },
                    Message::DebouncedSearchTick,
                );
            }
            Message::DebouncedSearchTick(seq) => {
                if seq == self.search_seq {
                    return self.update(Message::SubmitSearch);
                }
            }
            Message::SubmitSearch => {
                let q = self.search_query.trim().to_string();
                if q.is_empty() {
                    return Task::none();
                }
                if let Some(token) = self.auth_config.access_token.clone() {
                    self.is_searching = true;
                    self.search_error = None;
                    let proxy = self.auth_config.proxy_url.clone();
                    return Task::perform(
                        async move { api::search_catalog(&token, &proxy, &q).await },
                        Message::SearchCompleted,
                    );
                }
            }
            Message::SearchCompleted(res) => {
                self.is_searching = false;
                match res {
                    Ok(sr) => {
                        self.search_error = None;
                        self.search_result = sr;
                        return self.enqueue_visible_covers();
                    }
                    Err(err) => {
                        self.search_error = Some(err);
                    }
                }
            }
            Message::OpenCategory(cat) => {
                self.search_query = cat;
                self.show_connect_modal = false;
                if self.route != Route::Search {
                    self.history.push(self.route.clone());
                    self.route = Route::Search;
                    self.route_anim_t = 0.0;
                }
                return self.update(Message::SubmitSearch);
            }
            Message::OpenExternalPlaylist(pl) => {
                let id = pl.id.clone();
                let title_hint = pl.name.clone();
                let needs_tracks = self
                    .external_playlists
                    .get(&id)
                    .map(|p| p.tracks.is_empty())
                    .unwrap_or(pl.tracks.is_empty());
                self.external_playlists.entry(id.clone()).or_insert(pl);
                let nav_task = self.update(Message::Navigate(Route::ExternalPlaylist(id.clone())));
                if needs_tracks {
                    if let Some(token) = self.auth_config.access_token.clone() {
                        let proxy = self.auth_config.proxy_url.clone();
                        let id_clone = id.clone();
                        return Task::batch([
                            nav_task,
                            Task::perform(
                                load_any_playlist_tracks(token, proxy, id_clone, title_hint),
                                move |res| Message::ExternalPlaylistTracksLoaded(id.clone(), res),
                            ),
                        ]);
                    }
                }
                return nav_task;
            }
            Message::OpenShowUrl(url) => {
                if !url.trim().is_empty() {
                    let _ = open::that(&url);
                }
            }
            Message::ExternalPlaylistTracksLoaded(id, res) => match res {
                Ok(tracks) => {
                    if let Some(pl) = self.external_playlists.get_mut(&id) {
                        pl.tracks = tracks;
                        let mix_on = self.mix_enabled.contains(&id);
                        let tc = if mix_on { Some(pl.tracks.clone()) } else { None };
                        let mut t = vec![self.enqueue_visible_covers()];
                        if let Some(tracks_copy) = tc {
                            t.push(self.enqueue_features_for_tracks(&tracks_copy));
                        }
                        return Task::batch(t);
                    }
                }
                Err(err) => {
                    api::app_log(&format!("ui: ExternalPlaylistTracksLoaded ERR ({id}): {err}"));
                    self.playback_notice = Some(err);
                }
            }
            Message::OpenArtist(artist_id) => {
                if artist_id.is_empty() {
                    return Task::none();
                }
                let nav_task = self.update(Message::Navigate(Route::Artist(artist_id.clone())));
                if !self.artist_details.contains_key(&artist_id) {
                    if let Some(token) = self.auth_config.access_token.clone() {
                        let proxy = self.auth_config.proxy_url.clone();
                        let aid = artist_id.clone();
                        let aid_chk = artist_id.clone();
                        let tok_chk = token.clone();
                        let prx_chk = proxy.clone();
                        return Task::batch([
                            nav_task,
                            Task::perform(
                                async move {
                                    let (summary, albums) =
                                        api::fetch_artist_detail(&token, &proxy, &aid).await?;
                                    let mut top = api::search_artist_popular_tracks(
                                        &token,
                                        &proxy,
                                        &summary.name,
                                    )
                                    .await;
                                    if top.len() < 4 {
                                        for al in albums.iter().take(2) {
                                            if let Ok(al_det) =
                                                api::fetch_album_detail(&token, &proxy, &al.id).await
                                            {
                                                for t in al_det.tracks {
                                                    if !top.iter().any(|x| x.id == t.id) {
                                                        top.push(t);
                                                    }
                                                }
                                            }
                                            if top.len() >= 10 {
                                                break;
                                            }
                                        }
                                    }
                                    top.truncate(10);
                                    Ok((summary, albums, top))
                                },
                                move |res| Message::ArtistLoaded(artist_id.clone(), res),
                            ),
                            Task::perform(
                                async move {
                                    let followed = api::check_artist_followed(&tok_chk, &prx_chk, &aid_chk).await;
                                    (aid_chk, followed)
                                },
                                |(id, f)| Message::ArtistFollowChecked(id, f),
                            ),
                        ]);
                    }
                }
                return nav_task;
            }
            Message::ArtistLoaded(id, res) => {
                if let Ok(data) = res {
                    let tc = if self.mix_enabled.contains(&format!("artist:{id}")) {
                        Some(data.2.clone())
                    } else {
                        None
                    };
                    self.artist_details.insert(id, data);
                    let mut t = vec![self.enqueue_visible_covers()];
                    if let Some(tracks_copy) = tc {
                        t.push(self.enqueue_features_for_tracks(&tracks_copy));
                    }
                    return Task::batch(t);
                }
            }
            Message::OpenAlbum(album_id) => {
                if album_id.is_empty() {
                    return Task::none();
                }
                let nav_task = self.update(Message::Navigate(Route::Album(album_id.clone())));
                if !self.album_details.contains_key(&album_id) {
                    if let Some(token) = self.auth_config.access_token.clone() {
                        let proxy = self.auth_config.proxy_url.clone();
                        let al_id = album_id.clone();
                        return Task::batch([
                            nav_task,
                            Task::perform(
                                async move { api::fetch_album_detail(&token, &proxy, &al_id).await },
                                move |res| Message::AlbumLoaded(album_id.clone(), res),
                            ),
                        ]);
                    }
                }
                return nav_task;
            }
            Message::AlbumLoaded(id, res) => {
                if let Ok(mut al) = res {
                    if let Some(u) = &al.image_url {
                        if let Some(col) = self.cover_accents.get(u) {
                            al.accent = *col;
                        }
                    }
                    let tc = if self.mix_enabled.contains(&format!("album:{id}")) {
                        Some(al.tracks.clone())
                    } else {
                        None
                    };
                    self.album_details.insert(id, al);
                    let mut t = vec![self.enqueue_visible_covers()];
                    if let Some(tracks_copy) = tc {
                        t.push(self.enqueue_features_for_tracks(&tracks_copy));
                    }
                    return Task::batch(t);
                }
            }
            Message::PlayFromSource(src) => {
                if let Some(tr) = self.track_for_source(&src) {
                    self.now_playing = Some(tr.clone());
                    self.active_source = Some(src);
                    if !tr.id.is_empty() {
                        self.auth_config.last_track = Some(tr.clone());
                        let _ = self.auth_config.save();
                    }
                    self.position_secs = 0.0;
                    self.last_tick_at = Some(Instant::now());
                    self.last_lyric_active = None;
                    self.lyric_offset_secs = 0.0;
                    self.lyrics_scroll_y = 0.0;
                    self.crossfade_triggered_id = None;
                    let incoming_mix = self.incoming_mix_transition().map(|(_, _, trans)| {
                        let bpm = self.mix_stats(&tr).bpm;
                        (trans.overlap_secs(bpm), trans.volume_curve)
                    });
                    if self.pending_seek_secs.is_none() && incoming_mix.is_none() {
                        self.mix_active_progress = None;
                        if let Some(dsp) = &self.mix_dsp {
                            dsp.clear_fx();
                        }
                    }
                    let active_fade = incoming_mix
                        .as_ref()
                        .map(|(f, _)| *f)
                        .unwrap_or(self.crossfade_secs as f32);
                    if active_fade > 0.0 && incoming_mix.is_some() {
                        let fade_in_len = (active_fade * 0.55).clamp(1.0, 5.0);
                        self.crossfade_fade_in_rem = fade_in_len;
                        let curve = incoming_mix
                            .map(|(_, c)| c)
                            .unwrap_or_else(|| "Перекрытие".to_string());
                        self.mix_in_curve = Some((curve, fade_in_len));
                    } else if active_fade > 0.0 {
                        let fade_in_len = (active_fade * 0.50).clamp(0.8, 4.5);
                        self.crossfade_fade_in_rem = fade_in_len;
                        self.mix_in_curve = Some(("Плавный переход".to_string(), fade_in_len));
                    } else {
                        self.crossfade_fade_in_rem = 0.0;
                        self.mix_in_curve = None;
                        if let Some(eng) = &self.engine {
                            if !self.muted {
                                eng.set_volume(self.volume);
                            }
                        }
                    }
                    if let Some(engine) = &self.engine {
                        if !tr.id.is_empty() {
                            engine.load_and_play(&tr.id);
                            self.is_playing = true;
                            self.playback_notice = None;
                        } else {
                            self.is_playing = false;
                            self.playback_notice =
                                Some("Connect Spotify account to stream real tracks".into());
                        }
                    } else {
                        self.is_playing = false;
                        self.playback_notice = Some(if self.auth_config.access_token.is_some() {
                            "Audio engine is initializing...".into()
                        } else {
                            "Sign in with Spotify to play full tracks".into()
                        });
                    }
                    self.sync_smtc_metadata();
                    self.sync_discord_rpc();
                    let covers = self.enqueue_visible_covers();
                    let lyrics = self.enqueue_lyrics_for_current();
                    let vid = if self.route == Route::Video {
                        self.enqueue_video_for_current()
                    } else {
                        self.video_info = None;
                        self.video_frame = None;
                        Task::none()
                    };
                    return Task::batch([covers, lyrics, vid]);
                }
            }
            Message::PlayPlaylistFromTop(pl_idx) => {
                let is_current_pl = matches!(
                    self.active_source,
                    Some(TrackSource::Playlist(idx, _)) if idx == pl_idx
                );
                if is_current_pl {
                    return self.update(Message::TogglePlay);
                }
                if let Some(pl) = self.playlists.get(pl_idx).cloned() {
                    if !pl.tracks.is_empty() {
                        return self.update(Message::PlayFromSource(TrackSource::Playlist(pl_idx, 0)));
                    } else if let Some(token) = self.auth_config.access_token.clone() {
                        self.pending_autoplay_pl = Some(pl_idx);
                        let proxy = self.auth_config.proxy_url.clone();
                        return Task::perform(
                            load_any_playlist_tracks(token, proxy, pl.id, pl.name),
                            move |res| Message::PlaylistTracksLoaded(pl_idx, res),
                        );
                    }
                }
            }
            Message::PlayMixFromTop(mix_idx) => {
                let is_current_mix = matches!(
                    self.active_source,
                    Some(TrackSource::Mix(idx, _)) if idx == mix_idx
                );
                if is_current_mix {
                    return self.update(Message::TogglePlay);
                }
                if let Some(pl) = self.daily_mixes.get(mix_idx) {
                    if !pl.tracks.is_empty() {
                        return self.update(Message::PlayFromSource(TrackSource::Mix(mix_idx, 0)));
                    }
                }
            }
            Message::PlayExternalPlaylistFromTop(id) => {
                let is_current = matches!(
                    &self.active_source,
                    Some(TrackSource::ExternalPlaylist(cur_id, _)) if cur_id == &id
                );
                if is_current {
                    return self.update(Message::TogglePlay);
                }
                if let Some(pl) = self.external_playlists.get(&id).cloned() {
                    if !pl.tracks.is_empty() {
                        return self.update(Message::PlayFromSource(
                            TrackSource::ExternalPlaylist(id, 0),
                        ));
                    } else if let Some(engine) = &self.engine {
                        engine.load_context_and_play(&format!("spotify:playlist:{id}"));
                        self.active_source = Some(TrackSource::ExternalPlaylist(id, 0));
                        self.is_playing = true;
                        self.position_secs = 0.0;
                        self.now_playing = Some(Track {
                            id: String::new(),
                            title: pl.name.clone(),
                            artist: pl.owner.clone(),
                            artist_id: None,
                            album: pl.name.clone(),
                            album_id: None,
                            duration_secs: 0,
                            liked: false,
                            cover_url: pl.image_url.clone(),
                        });
                        self.sync_smtc_metadata();
                        self.sync_discord_rpc();
                        return self.enqueue_visible_covers();
                    }
                }
            }
            Message::PlayAlbumFromTop(id) => {
                let is_current = matches!(
                    &self.active_source,
                    Some(TrackSource::Album(cur_id, _)) if cur_id == &id
                );
                if is_current {
                    return self.update(Message::TogglePlay);
                }
                if let Some(al) = self.album_details.get(&id) {
                    if !al.tracks.is_empty() {
                        return self.update(Message::PlayFromSource(TrackSource::Album(id, 0)));
                    }
                }
            }
            Message::PlayArtistFromTop(id) => {
                let is_current = matches!(
                    &self.active_source,
                    Some(TrackSource::ArtistTop(cur_id, _)) if cur_id == &id
                );
                if is_current {
                    return self.update(Message::TogglePlay);
                }
                if let Some((_, _, tracks)) = self.artist_details.get(&id) {
                    if !tracks.is_empty() {
                        return self.update(Message::PlayFromSource(TrackSource::ArtistTop(id, 0)));
                    }
                }
            }
            Message::ToggleFollowArtist(id) => {
                let now_followed = !self.followed_artist_ids.contains(&id);
                if now_followed {
                    self.followed_artist_ids.insert(id.clone());
                } else {
                    self.followed_artist_ids.remove(&id);
                }
                if let Some(token) = self.auth_config.access_token.clone() {
                    let proxy = self.auth_config.proxy_url.clone();
                    let id_req = id.clone();
                    return Task::perform(
                        async move {
                            let r = api::set_artist_followed(&token, &proxy, &id_req, now_followed).await;
                            (id_req, now_followed, r)
                        },
                        |(id, f, r)| Message::FollowCompleted(id, f, r),
                    );
                }
            }
            Message::ArtistFollowChecked(id, followed) => {
                if followed {
                    self.followed_artist_ids.insert(id);
                } else {
                    self.followed_artist_ids.remove(&id);
                }
            }
            Message::FollowCompleted(id, attempted, res) => {
                match res {
                    Ok(()) => {
                        self.playback_notice = None;
                        return self.update(Message::SyncNow);
                    }
                    Err(err) => {
                        if attempted {
                            self.followed_artist_ids.remove(&id);
                        } else {
                            self.followed_artist_ids.insert(id);
                        }
                        self.playback_notice = Some(format!(
                            "Не удалось обновить подписку: {err}. Нажмите профиль -> Войти заново, чтобы выдать доступ."
                        ));
                    }
                }
            }
            Message::ToggleCollectionMix(cid) => {
                let enabled = if !self.mix_enabled.remove(&cid) {
                    self.mix_enabled.insert(cid.clone());
                    true
                } else {
                    false
                };
                self.auth_config.mix_enabled = self.mix_enabled.clone();
                let _ = self.auth_config.save();
                if enabled {
                    if let Some(tc) = self.collection_tracks_clone(&cid) {
                        return self.enqueue_features_for_tracks(&tc);
                    }
                }
            }
            Message::OpenTransitionEditor(cid, tr_idx, a, b) => {
                let key = format!("{cid}:{tr_idx}");
                let existing = if let Some(t) = self.mix_transitions.get(&key) {
                    t.clone()
                } else {
                    let fa = self.mix_stats(&a);
                    let fb = self.mix_stats(&b);
                    MixTransition::smart_for_pair(&fa, &fb)
                };
                self.draft_transition = existing;
                self.editing_transition = Some((cid, tr_idx, a, b));
                self.right_panel = RightPanel::MixEditor;
            }
            Message::SetTransitionPreset(preset) => {
                self.draft_transition.apply_preset(preset);
            }
            Message::CycleTransitionBars => {
                self.draft_transition.bars = match self.draft_transition.bars {
                    2 => 4,
                    4 => 8,
                    8 => 16,
                    _ => 2,
                };
            }
            Message::CycleTransitionVolume => {
                self.draft_transition.volume_curve = match self.draft_transition.volume_curve.as_str() {
                    "Перекрытие" => "Плавный переход".into(),
                    "Плавный переход" => "Нарастание + быстрый выход".into(),
                    "Нарастание + быстрый выход" => "Быстрый вход + медленный выход".into(),
                    "Быстрый вход + медленный выход" => "Резкий переход".into(),
                    _ => "Перекрытие".into(),
                };
            }
            Message::CycleTransitionEq => {
                self.draft_transition.eq_mode = match self.draft_transition.eq_mode.as_str() {
                    "Замена баса в центре" => "Замена баса в начале".into(),
                    "Замена баса в начале" => "Резкий срез баса".into(),
                    "Резкий срез баса" => "Плавный срез баса".into(),
                    "Плавный срез баса" => "Трёхполосное затухание".into(),
                    "Трёхполосное затухание" => "Нет".into(),
                    _ => "Замена баса в центре".into(),
                };
            }
            Message::CycleTransitionFilter => {
                self.draft_transition.filter_mode = match self.draft_transition.filter_mode.as_str() {
                    "Выход через НЧ-фильтр" => "Выход через ВЧ-фильтр".into(),
                    "Выход через ВЧ-фильтр" => "Вход и выход НЧ".into(),
                    "Вход и выход НЧ" => "Вход и выход ВЧ".into(),
                    "Вход и выход ВЧ" => "Нет".into(),
                    _ => "Выход через НЧ-фильтр".into(),
                };
            }
            Message::CycleTransitionFx => {
                self.draft_transition.fx_effect = match self.draft_transition.fx_effect.as_str() {
                    "Эхо ½" => "Эхо ¾".into(),
                    "Эхо ¾" => "Эхо 1".into(),
                    "Эхо 1" => "Дилей ½".into(),
                    "Дилей ½" => "Реверберация".into(),
                    "Реверберация" => "Шум + затухание".into(),
                    "Шум + затухание" => "Нет".into(),
                    _ => "Эхо ½".into(),
                };
            }
            Message::CycleTransitionLoop => {
                self.draft_transition.loop_mode = match self.draft_transition.loop_mode.as_str() {
                    "Нет" => "Луп 1 доля".into(),
                    "Луп 1 доля" => "Луп 2 доли".into(),
                    "Луп 2 доли" => "Луп 4 доли".into(),
                    "Луп 4 доли" => "Луп 8 долей".into(),
                    "Луп 8 долей" => "Сокращение вдвое".into(),
                    _ => "Нет".into(),
                };
            }
            Message::ToggleKeyNotation => {
                self.mix_standard_key = !self.mix_standard_key;
            }
            Message::SetTransitionOutTrim(secs) => {
                self.draft_transition.out_trim_secs = secs;
            }
            Message::SetTransitionInSkip(secs) => {
                self.draft_transition.in_skip_secs = secs;
            }
            Message::SaveTransition => {
                if let Some((cid, tr_idx, _, _)) = &self.editing_transition {
                    let key = format!("{cid}:{tr_idx}");
                    self.mix_transitions.insert(key, self.draft_transition.clone());
                    self.mix_enabled.insert(cid.clone());
                    self.auth_config.mix_enabled = self.mix_enabled.clone();
                    self.auth_config.mix_transitions = self.mix_transitions.clone();
                    let _ = self.auth_config.save();
                }
            }
            Message::PreviewTransition => {
                if let Some((cid, tr_idx, a, _)) = self.editing_transition.clone() {
                    let key = format!("{cid}:{tr_idx}");
                    self.mix_transitions.insert(key, self.draft_transition.clone());
                    self.mix_enabled.insert(cid.clone());
                    let trim = (self.draft_transition.out_trim_secs as f32).max(1.0);
                    let target_pos = ((a.duration_secs as f32) - trim - 3.5).max(0.0);
                    let src = if let Some(m_idx) = self.daily_mixes.iter().position(|m| m.id == cid) {
                        Some(TrackSource::Mix(m_idx, tr_idx))
                    } else if let Some(p_idx) = self.playlists.iter().position(|p| p.id == cid) {
                        Some(TrackSource::Playlist(p_idx, tr_idx))
                    } else if self.external_playlists.contains_key(&cid) {
                        Some(TrackSource::ExternalPlaylist(cid.clone(), tr_idx))
                    } else if let Some(aid) = cid.strip_prefix("artist:") {
                        Some(TrackSource::ArtistTop(aid.to_string(), tr_idx))
                    } else if let Some(alid) = cid.strip_prefix("album:") {
                        Some(TrackSource::Album(alid.to_string(), tr_idx))
                    } else {
                        None
                    };
                    if let Some(s) = src {
                        self.crossfade_triggered_id = None;
                        let already_this = self.now_playing.as_ref().is_some_and(|t| t.id == a.id) && self.is_playing;
                        if already_this {
                            return self.update(Message::Seek(target_pos));
                        } else {
                            self.pending_seek_secs = Some(target_pos);
                            return self.update(Message::PlayFromSource(s));
                        }
                    }
                }
            }
            Message::SmartOrderMix(cid) => {
                let feats = self.track_features.clone();
                if let Some(tracks) = self.collection_tracks_mut(&cid) {
                    smart_order_for_mix(tracks, &feats);
                    self.mix_enabled.insert(cid.clone());
                    self.auth_config.mix_enabled = self.mix_enabled.clone();
                    let _ = self.auth_config.save();
                }
            }
            Message::AutoConfigureAllMix(cid) => {
                if let Some(tracks) = self.collection_tracks_clone(&cid) {
                    for idx in 0..tracks.len().saturating_sub(1) {
                        let fa = self.mix_stats(&tracks[idx]);
                        let fb = self.mix_stats(&tracks[idx + 1]);
                        let trans = MixTransition::smart_for_pair(&fa, &fb);
                        self.mix_transitions.insert(format!("{cid}:{idx}"), trans);
                    }
                    self.mix_enabled.insert(cid);
                    self.auth_config.mix_enabled = self.mix_enabled.clone();
                    self.auth_config.mix_transitions = self.mix_transitions.clone();
                    let _ = self.auth_config.save();
                }
            }
            Message::AudioFeaturesLoaded(feats) => {
                for (id, f) in feats {
                    self.fetching_features.remove(&id);
                    self.track_features.insert(id, f);
                }
            }
            Message::TogglePlay => {
                if let Some(engine) = &self.engine {
                    if self.is_playing {
                        engine.pause();
                        self.is_playing = false;
                    } else if let Some(tr) = &self.now_playing {
                        if !tr.id.is_empty() {
                            if self.position_secs <= 0.1 {
                                engine.load_and_play(&tr.id);
                            } else {
                                engine.play();
                            }
                            self.is_playing = true;
                            self.playback_notice = None;
                        }
                    }
                } else {
                    self.is_playing = false;
                    self.playback_notice = Some(if self.auth_config.access_token.is_some() {
                        "Audio engine is still starting — try again in a second".into()
                    } else {
                        "Sign in with Spotify first to stream audio".into()
                    });
                }
                if let Some(mk) = &self.media_keys {
                    mk.update_playback(self.is_playing, self.position_secs);
                }
                self.sync_discord_rpc();
            }
            Message::NextTrack => {
                if let Some((_, list, cur_idx)) = self.active_track_list() {
                    if !list.is_empty() {
                        let next_idx = if self.shuffle && list.len() > 1 {
                            ((self.anim_tick as usize) + cur_idx + 1) % list.len()
                        } else {
                            (cur_idx + 1) % list.len()
                        };
                        let next_src = match self.active_source.clone() {
                            Some(TrackSource::Playlist(p, _)) => TrackSource::Playlist(p, next_idx),
                            Some(TrackSource::Mix(m, _)) => TrackSource::Mix(m, next_idx),
                            Some(TrackSource::ExternalPlaylist(id, _)) => {
                                TrackSource::ExternalPlaylist(id, next_idx)
                            }
                            Some(TrackSource::Album(id, _)) => TrackSource::Album(id, next_idx),
                            Some(TrackSource::ArtistTop(id, _)) => {
                                TrackSource::ArtistTop(id, next_idx)
                            }
                            Some(TrackSource::Recent(_)) => TrackSource::Recent(next_idx),
                            Some(TrackSource::Search(_)) => TrackSource::Search(next_idx),
                            None => return Task::none(),
                        };
                        return self.update(Message::PlayFromSource(next_src));
                    }
                }
            }
            Message::PrevTrack => {
                if self.position_secs > 3.0 {
                    return self.update(Message::Seek(0.0));
                }
                if let Some((_, list, cur_idx)) = self.active_track_list() {
                    if !list.is_empty() {
                        let prev_idx = if cur_idx == 0 {
                            list.len() - 1
                        } else {
                            cur_idx - 1
                        };
                        let prev_src = match self.active_source.clone() {
                            Some(TrackSource::Playlist(p, _)) => TrackSource::Playlist(p, prev_idx),
                            Some(TrackSource::Mix(m, _)) => TrackSource::Mix(m, prev_idx),
                            Some(TrackSource::ExternalPlaylist(id, _)) => {
                                TrackSource::ExternalPlaylist(id, prev_idx)
                            }
                            Some(TrackSource::Album(id, _)) => TrackSource::Album(id, prev_idx),
                            Some(TrackSource::ArtistTop(id, _)) => {
                                TrackSource::ArtistTop(id, prev_idx)
                            }
                            Some(TrackSource::Recent(_)) => TrackSource::Recent(prev_idx),
                            Some(TrackSource::Search(_)) => TrackSource::Search(prev_idx),
                            None => return Task::none(),
                        };
                        return self.update(Message::PlayFromSource(prev_src));
                    }
                }
            }
            Message::ToggleShuffle => self.shuffle = !self.shuffle,
            Message::CycleRepeat => self.repeat_mode = (self.repeat_mode + 1) % 3,
            Message::CycleCrossfade => {
                self.crossfade_secs = match self.crossfade_secs {
                    0 => 3,
                    3 => 5,
                    5 => 8,
                    8 => 12,
                    _ => 0,
                };
                self.auth_config.crossfade_secs = self.crossfade_secs;
                let _ = self.auth_config.save();
            }
            Message::Seek(val) => {
                self.position_secs = val;
                self.resync_video_stream();
                if let Some(engine) = &self.engine {
                    engine.seek_secs(val);
                }
                if let Some(mk) = &self.media_keys {
                    mk.update_playback(self.is_playing, self.position_secs);
                }
                self.sync_discord_rpc();
            }
            Message::VolumeChanged(val) => {
                self.volume = val;
                self.muted = val <= 0.01;
                if let Some(engine) = &self.engine {
                    engine.set_volume(val);
                }
            }
            Message::ToggleMute => {
                if self.muted {
                    self.muted = false;
                    self.volume = if self.pre_mute_volume > 1.0 {
                        self.pre_mute_volume
                    } else {
                        75.0
                    };
                } else {
                    self.pre_mute_volume = self.volume;
                    self.muted = true;
                    self.volume = 0.0;
                }
                if let Some(engine) = &self.engine {
                    engine.set_volume(self.volume);
                }
            }
            Message::ToggleLikeCurrent => {
                if let Some(tr) = &mut self.now_playing {
                    tr.liked = !tr.liked;
                    let liked = tr.liked;
                    let id = tr.id.clone();
                    if let Some(TrackSource::Playlist(pl_idx, tr_idx)) = &self.active_source {
                        if let Some(pl) = self.playlists.get_mut(*pl_idx) {
                            if let Some(item) = pl.tracks.get_mut(*tr_idx) {
                                item.liked = liked;
                            }
                        }
                    }
                    if let Some(token) = self.auth_config.access_token.clone() {
                        let proxy = self.auth_config.proxy_url.clone();
                        return Task::perform(
                            async move { api::set_track_liked(&token, &proxy, &id, liked).await },
                            |_| Message::NoOp,
                        );
                    }
                }
            }
            Message::ToggleLikeAt(pl_idx, tr_idx) => {
                if let Some(pl) = self.playlists.get_mut(pl_idx) {
                    if let Some(tr) = pl.tracks.get_mut(tr_idx) {
                        tr.liked = !tr.liked;
                        let liked = tr.liked;
                        let id = tr.id.clone();
                        if let Some(curr) = &mut self.now_playing {
                            if curr.id == id && !id.is_empty() {
                                curr.liked = liked;
                            }
                        }
                        if let Some(token) = self.auth_config.access_token.clone() {
                            let proxy = self.auth_config.proxy_url.clone();
                            return Task::perform(
                                async move { api::set_track_liked(&token, &proxy, &id, liked).await },
                                |_| Message::NoOp,
                            );
                        }
                    }
                }
            }
            Message::AnimTick => {
                self.anim_tick = self.anim_tick.wrapping_add(1);
                let now = Instant::now();
                let dt = self
                    .last_tick_at
                    .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
                    .unwrap_or(0.033)
                    .clamp(0.005, 0.2);
                self.last_tick_at = Some(now);

                // Smooth ambient color interpolation
                let tgt = self.target_accent();
                let k = (dt * 6.0).clamp(0.02, 0.35);
                self.animated_accent = Color::from_rgb(
                    self.animated_accent.r + (tgt.r - self.animated_accent.r) * k,
                    self.animated_accent.g + (tgt.g - self.animated_accent.g) * k,
                    self.animated_accent.b + (tgt.b - self.animated_accent.b) * k,
                );
                if self.route_anim_t < 1.0 {
                    self.route_anim_t = (self.route_anim_t + dt * 5.2).min(1.0);
                }
                if self.lightbox_anim_t < 1.0 {
                    self.lightbox_anim_t = (self.lightbox_anim_t + dt * 5.8).min(1.0);
                }

                if self.is_playing {
                    if let Some(tr) = &self.now_playing {
                        let dur = tr.duration_secs as f32;
                        if dur > 0.0 && self.position_secs + dt < dur {
                            self.position_secs += dt;
                        }

                        // Mix Mode: keep Track A at full energy into switch_at, run real DSP overlap ON TOP of Track B
                        let active_mix = self.current_mix_transition();
                        let track_bpm = self.mix_stats(&tr).bpm;
                        let (fade_window, out_trim, in_skip, mix_pair_meta, mix_trans_opt) =
                            if let Some((cid, tr_idx, trans)) = active_mix {
                                let ov = trans.overlap_secs(track_bpm);
                                let trim = trans.out_trim_secs as f32;
                                let skip = trans.in_skip_secs as f32;
                                (ov, trim, skip, Some((cid, tr_idx)), Some(trans))
                            } else {
                                (self.crossfade_secs as f32, 0.0_f32, 0.0_f32, None, None)
                            };

                        if fade_window > 0.0 && !self.muted && dur > (out_trim + 3.0) {
                            let remaining = (dur - self.position_secs).max(0.0);
                            if self.crossfade_fade_in_rem > 0.0 {
                                self.crossfade_fade_in_rem = (self.crossfade_fade_in_rem - dt).max(0.0);
                                let (curve_name, total_in) = self
                                    .mix_in_curve
                                    .clone()
                                    .unwrap_or_else(|| ("Перекрытие".to_string(), (fade_window * 0.5).max(0.8)));
                                let u = (1.0 - (self.crossfade_fade_in_rem / total_in.max(0.5))).clamp(0.0, 1.0);
                                let dummy = MixTransition {
                                    volume_curve: curve_name,
                                    ..Default::default()
                                };
                                // Keep Track B incoming strong right underneath overlapping Track A tail
                                let frac = dummy.in_gain(u).max(0.42);
                                if let Some(eng) = &self.engine {
                                    eng.set_volume((self.volume * frac).max(1.0));
                                }
                                if let Some((c, idx, _)) = &self.mix_active_progress {
                                    let c = c.clone();
                                    let idx = *idx;
                                    self.mix_active_progress = Some((c, idx, (0.4 + 0.6 * u).clamp(0.0, 1.0)));
                                }
                            } else if let Some(t) = &mix_trans_opt {
                                // Mix Mode: NEVER silence Track A to 0 before Track B starts!
                                // Build Echo/Reverb/Riser into switch_at, then overlay full Track A tail OVER Track B!
                                let switch_at = out_trim.max(1.0);
                                let buildup = (fade_window * 0.45).clamp(1.8, 4.0);
                                let fade_start = switch_at + buildup;
                                if remaining <= fade_start {
                                    let u = ((fade_start - remaining) / buildup.max(0.5)).clamp(0.0, 1.0);
                                    if let Some((cid, tr_idx)) = mix_pair_meta.clone() {
                                        self.mix_active_progress = Some((cid, tr_idx, u * 0.4));
                                    }
                                    if let Some(dsp) = &self.mix_dsp {
                                        let params = MixDspParams {
                                            active_outro: true,
                                            progress_u: u,
                                            bpm: track_bpm,
                                            master_vol: (self.volume / 100.0).clamp(0.05, 1.0),
                                            eq_mode: t.eq_mode.clone(),
                                            filter_mode: t.filter_mode.clone(),
                                            fx_effect: t.fx_effect.clone(),
                                            loop_mode: t.loop_mode.clone(),
                                        };
                                        dsp.update_outro(params);
                                    }
                                    if remaining <= switch_at
                                        && self.crossfade_triggered_id.as_deref() != Some(&tr.id)
                                    {
                                        self.crossfade_triggered_id = Some(tr.id.clone());
                                        if let Some(dsp) = &self.mix_dsp {
                                            let params = MixDspParams {
                                                active_outro: false,
                                                progress_u: 1.0,
                                                bpm: track_bpm,
                                                master_vol: (self.volume / 100.0).clamp(0.05, 1.0),
                                                eq_mode: t.eq_mode.clone(),
                                                filter_mode: t.filter_mode.clone(),
                                                fx_effect: t.fx_effect.clone(),
                                                loop_mode: t.loop_mode.clone(),
                                            };
                                            dsp.trigger_overlap_tail(fade_window.clamp(2.5, 10.0), &params);
                                        }
                                        if in_skip > 0.0 {
                                            self.pending_seek_secs = Some(in_skip);
                                        }
                                        return self.update(Message::NextTrack);
                                    }
                                } else {
                                    self.mix_active_progress = None;
                                    if let Some(dsp) = &self.mix_dsp {
                                        dsp.update_outro(MixDspParams::default());
                                    }
                                }
                            } else {
                                // Global simple crossfade (when Mix Mode is off)
                                let fade_start = fade_window;
                                if remaining <= fade_start {
                                    let frac = (remaining / fade_window.max(0.5)).clamp(0.06, 1.0);
                                    if let Some(eng) = &self.engine {
                                        eng.set_volume((self.volume * frac).max(1.0));
                                    }
                                    if remaining <= 0.35 && self.crossfade_triggered_id.as_deref() != Some(&tr.id) {
                                        self.crossfade_triggered_id = Some(tr.id.clone());
                                        return self.update(Message::NextTrack);
                                    }
                                }
                            }
                        } else {
                            self.mix_active_progress = None;
                            if let Some(dsp) = &self.mix_dsp {
                                dsp.update_outro(MixDspParams::default());
                            }
                        }
                    }
                }

                // Smooth Apple Music-style lyrics entrance & interpolated scroll
                if self.lyric_reveal_t < 1.0 {
                    self.lyric_reveal_t = (self.lyric_reveal_t + dt * 5.2).min(1.0);
                }
                // Track active lyric line on every playback tick so Discord RPC updates live everywhere
                let lyr_pos = self.lyric_pos();
                let cur_lyric_idx = self.lyrics.as_ref().and_then(|lyr| lyr.active_index(lyr_pos));
                if cur_lyric_idx != self.last_lyric_active {
                    self.last_lyric_active = cur_lyric_idx;
                    self.lyric_reveal_t = 0.0;
                    self.sync_discord_rpc();
                }
                if self.route == Route::Lyrics && self.lyrics.is_some() {
                    let target_y = self.compute_lyrics_scroll_target();
                    if (self.lyrics_scroll_y - target_y).abs() > 0.0015 {
                        let step = (dt * 11.0).clamp(0.08, 0.45);
                        self.lyrics_scroll_y += (target_y - self.lyrics_scroll_y) * step;
                        return scrollable::snap_to(
                            self.lyrics_scroll_id.clone(),
                            scrollable::RelativeOffset {
                                x: 0.0,
                                y: self.lyrics_scroll_y,
                            },
                        );
                    }
                }
            }
            Message::HoverTrack(idx) => {
                self.hovered_track_row = idx;
            }
            Message::HoverCard(key) => {
                self.hovered_card_key = key;
            }
            Message::ToggleConnectModal => {
                self.show_connect_modal = !self.show_connect_modal;
            }
            Message::ToggleDevSettings => {
                self.show_dev_settings = !self.show_dev_settings;
                if self.show_dev_settings {
                    if self.client_id_input.trim().is_empty() {
                        self.setup_step = 0;
                    } else if self.auth_config.refresh_token.is_none() {
                        self.setup_step = 1;
                    } else if self.soloist_key_input.trim().is_empty() {
                        self.setup_step = 2;
                    }
                }
            }
            Message::SetSetupStep(step) => {
                self.show_dev_settings = true;
                self.setup_step = step.min(2);
                self.setup_notice = None;
            }
            Message::SetLanguage(lang) => {
                let norm = if lang == "en" { "en" } else { "ru" }.to_string();
                self.auth_config.language = norm;
                let _ = self.auth_config.save();
                if self.auth_config.refresh_token.is_none() && !self.is_connecting {
                    self.auth_status = self.tr("Войти", "Sign in").into();
                }
                if self.auth_config.soloist_api_key.trim().is_empty() && !self.is_activating_audio {
                    self.soloist_status = self
                        .tr("Нужен Soloist API Key", "Soloist API Key needed")
                        .into();
                }
            }
            Message::OpenSpotifyDashboard => {
                let _ = open::that("https://developer.spotify.com/dashboard");
            }
            Message::CopyRedirectUri => {
                self.setup_notice = Some("Redirect URI скопирован: rustify://callback".into());
                return iced::clipboard::write("rustify://callback".to_string());
            }
            Message::ClientIdChanged(id) => {
                self.client_id_input = id;
            }
            Message::ProxyChanged(p) => {
                self.proxy_input = p;
            }
            Message::SoloistKeyChanged(k) => {
                self.soloist_key_input = k;
            }
            Message::PasteTo(field) => {
                return iced::clipboard::read().map(move |txt| Message::ApplyPasteTo(field, txt));
            }
            Message::ApplyPasteTo(field, txt_opt) => {
                if let Some(raw) = txt_opt {
                    let clean: String = raw.chars().filter(|c| !c.is_control()).collect();
                    let trimmed = clean.trim().to_string();
                    if !trimmed.is_empty() {
                        match field {
                            PasteField::ClientId => self.client_id_input = trimmed,
                            PasteField::SoloistKey => self.soloist_key_input = trimmed,
                            PasteField::Proxy => self.proxy_input = trimmed,
                            PasteField::LoginCallback => self.login_callback_input = trimmed,
                        }
                    }
                }
            }
            Message::OpenSignUp => {
                let _ = open::that("https://www.spotify.com/signup");
            }
            Message::OpenLogFile => {
                let p = api::log_path();
                if let Some(parent) = p.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if !p.exists() {
                    api::app_log("Log opened by user");
                }
                let _ = open::that(&p);
            }
            Message::OpenCoverLightbox(url, title, subtitle) => {
                self.cover_lightbox = Some((url, title, subtitle));
                self.lightbox_anim_t = 0.0;
            }
            Message::CloseCoverLightbox => {
                self.cover_lightbox = None;
                self.lightbox_anim_t = 1.0;
            }
            Message::OpenSoloistKeyPage => {
                let _ = open::that(player::SOLOIST_KEY_URL);
                self.show_connect_modal = true;
            }
            Message::SaveAndStartSoloist => {
                self.auth_config.client_id = self.client_id_input.trim().to_string();
                self.auth_config.proxy_url = self.proxy_input.trim().to_string();
                self.auth_config.soloist_api_key = self.soloist_key_input.trim().to_string();
                let _ = self.auth_config.save();
                return self.update(Message::ActivateAudio);
            }
            Message::RetryConnection => {
                self.is_connecting = true;
                self.auth_error = None;
                self.auth_status = "Подключение...".into();
                self.auth_config.client_id = self.client_id_input.trim().to_string();
                self.auth_config.proxy_url = self.proxy_input.trim().to_string();
                self.auth_config.soloist_api_key = self.soloist_key_input.trim().to_string();
                let _ = self.auth_config.save();
                let cfg = self.auth_config.clone();
                return Task::perform(hydrate_web_api(cfg), Message::WebHydrated);
            }
            Message::SyncNow => {
                if self.auth_config.refresh_token.is_some()
                    && !self.is_connecting
                    && !api::is_rate_limited()
                {
                    let cfg = self.auth_config.clone();
                    return Task::perform(hydrate_web_api(cfg), Message::BackgroundSynced);
                }
            }
            Message::StartLogin => {
                if self.client_id_input.trim().is_empty() {
                    self.show_connect_modal = true;
                    self.show_dev_settings = true;
                    self.setup_step = 0;
                    self.is_connecting = false;
                    self.auth_error = Some(
                        "Шаг 1: сначала создайте приложение в Spotify Dashboard (Redirect URI: rustify://callback) и вставьте Client ID ниже.".into(),
                    );
                    return Task::none();
                }
                self.login_seq = self.login_seq.wrapping_add(1);
                let seq = self.login_seq;
                let (verifier, challenge) = api::new_pkce_pair();
                self.pending_pkce_verifier = Some(verifier.clone());
                self.login_callback_input.clear();
                self.is_connecting = true;
                self.auth_error = None;
                self.auth_status = "Ожидание браузера...".into();
                let new_cid = self.client_id_input.trim().to_string();
                if self.auth_config.client_id != new_cid {
                    api::reset_rate_limit();
                }
                self.auth_config.client_id = new_cid;
                self.auth_config.proxy_url = self.proxy_input.trim().to_string();
                let _ = self.auth_config.save();
                let client_id = self.auth_config.client_id.clone();
                let proxy = self.auth_config.proxy_url.clone();
                return Task::perform(
                    async move { api::login_pkce_with_pair(client_id, proxy, verifier, challenge).await },
                    move |res| Message::AuthTokenReady(seq, res),
                );
            }
            Message::CancelLogin => {
                self.login_seq = self.login_seq.wrapping_add(1);
                api::cancel_pending_login();
                self.is_connecting = false;
                self.pending_pkce_verifier = None;
                self.auth_status = "Войти".into();
                self.auth_error = None;
            }
            Message::LoginCallbackInputChanged(s) => {
                self.login_callback_input = s;
            }
            Message::SubmitManualCallback => {
                let Some(code) = api::extract_code_from_callback(&self.login_callback_input) else {
                    self.auth_error = Some(
                        "Не найден параметр code= в ссылке. Скопируйте всю ссылку из адресной строки браузера после входа.".into(),
                    );
                    return Task::none();
                };
                let Some(verifier) = self.pending_pkce_verifier.clone() else {
                    self.auth_error = Some("Сначала нажмите «Войти ↗», чтобы открыть авторизацию.".into());
                    return Task::none();
                };
                self.login_seq = self.login_seq.wrapping_add(1);
                let seq = self.login_seq;
                self.is_connecting = true;
                self.auth_error = None;
                self.auth_status = "Завершение входа...".into();
                let client_id = self.client_id_input.trim().to_string();
                let proxy = self.proxy_input.trim().to_string();
                return Task::perform(
                    async move { api::exchange_pkce_code(client_id, code, verifier, proxy).await },
                    move |res| Message::AuthTokenReady(seq, res),
                );
            }
            Message::AuthTokenReady(seq, res) => {
                if seq != self.login_seq {
                    return Task::none();
                }
                self.pending_pkce_verifier = None;
                match res {
                    Ok(cfg) => {
                        api::app_log("ui: AuthTokenReady OK -> closing login modal, starting hydrate_web_api");
                        self.auth_config = cfg.clone();
                        self.show_connect_modal = false;
                        self.is_connecting = false;
                        self.auth_error = None;
                        self.auth_status = "Загрузка...".into();
                        let mut tasks = vec![Task::perform(
                            hydrate_web_api(cfg.clone()),
                            Message::WebHydrated,
                        )];
                        if let Some(id) = self.main_window_id {
                            tasks.push(iced::window::gain_focus(id));
                        }
                        if let Some(tok) = cfg.access_token.clone() {
                            if let Some(eng) = &self.engine {
                                eng.update_token(tok);
                            } else if !self.is_activating_audio
                                && !cfg.soloist_api_key.trim().is_empty()
                            {
                                self.is_activating_audio = true;
                                let key = cfg.soloist_api_key.clone();
                                let proxy = cfg.proxy_url.clone();
                                tasks.push(Task::perform(
                                    async move {
                                        AudioEngine::start(key, proxy, Some(tok)).await.map(Some)
                                    },
                                    Message::AudioReady,
                                ));
                            }
                        }
                        return Task::batch(tasks);
                    }
                    Err(err) => {
                        api::app_log(&format!("ui: AuthTokenReady ERR: {err}"));
                        self.is_connecting = false;
                        self.auth_error = Some(err);
                        self.auth_status = "Не подключено".into();
                        if let Some(id) = self.main_window_id {
                            return iced::window::gain_focus(id);
                        }
                    }
                }
            }
            Message::ActivateAudio => {
                let key = self.auth_config.soloist_api_key.trim().to_string();
                if key.is_empty() {
                    self.show_connect_modal = true;
                    self.playback_notice = Some(
                        "Paste your 1-time Spotify Soloist API Key below to enable native audio".into(),
                    );
                    return Task::none();
                }
                self.engine = None;
                self.is_activating_audio = true;
                self.soloist_status = "Starting Soloist...".into();
                self.playback_notice = Some("Starting Spotify Soloist...".into());
                let proxy = self.auth_config.proxy_url.clone();
                let tok = self.auth_config.access_token.clone();
                return Task::perform(
                    async move { AudioEngine::start(key, proxy, tok).await.map(Some) },
                    Message::AudioReady,
                );
            }
            Message::WebHydrated(res) => {
                self.is_connecting = false;
                match res {
                    Ok(bundle) => {
                        api::app_log(&format!(
                            "ui: WebHydrated OK: playlists={} mixes={} profile={}",
                            bundle.playlists.len(),
                            bundle.daily_mixes.len(),
                            bundle.profile.is_some()
                        ));
                        let saved_last = self
                            .auth_config
                            .last_track
                            .clone()
                            .or_else(|| bundle.config.last_track.clone());
                        self.auth_config = bundle.config;
                        self.auth_config.last_track = saved_last;
                        self.user_profile = bundle.profile;
                        self.recent_tracks = bundle.recent;
                        self.daily_mixes = bundle.daily_mixes;
                        self.recommended_stations = bundle.recommended_stations;
                        self.featured_playlists = bundle.featured_playlists;
                        self.top_2026 = bundle.top_2026;
                        self.podcast_shows = bundle.shows;
                        for pl in self
                            .recommended_stations
                            .iter()
                            .chain(self.featured_playlists.iter())
                            .chain(self.top_2026.iter())
                        {
                            self.external_playlists
                                .entry(pl.id.clone())
                                .and_modify(|existing| {
                                    if existing.tracks.is_empty() && !pl.tracks.is_empty() {
                                        existing.tracks = pl.tracks.clone();
                                    }
                                })
                                .or_insert_with(|| pl.clone());
                        }
                        self.top_artists = bundle.top_artists;
                        self.followed_artists = bundle.followed_artists;
                        self.followed_artist_ids = bundle.followed_artist_ids;
                        self.saved_albums = bundle.saved_albums;
                        self.needs_follow_reauth = bundle.needs_follow_reauth;
                        if !bundle.playlists.is_empty() {
                            self.playlists = bundle.playlists;
                            if !self.is_playing && self.auth_config.last_track.is_none() {
                                if let Some(rec) = self.recent_tracks.first().cloned() {
                                    self.now_playing = Some(rec);
                                    self.active_source = Some(TrackSource::Recent(0));
                                } else {
                                    self.now_playing =
                                        self.playlists.first().and_then(|p| p.tracks.first()).cloned();
                                    self.active_source = Some(TrackSource::Playlist(0, 0));
                                }
                            }
                        }
                        self.show_connect_modal = false;
                        self.auth_error = if bundle.rate_limited {
                            Some("Spotify API временно ограничил запросы (429). Подождите 1–2 мин и нажмите «Обновить сессию».".into())
                        } else {
                            None
                        };
                        if bundle.rate_limited {
                            self.playback_notice = Some(
                                "Spotify API временно вернул 429 — подождите 1–2 мин и нажмите «Обновить» в профиле (подробности в rustify.log)".into(),
                            );
                        }
                        self.auth_status = self
                            .user_profile
                            .as_ref()
                            .map(|p| p.display_name.clone())
                            .unwrap_or_else(|| {
                                if bundle.rate_limited {
                                    "Лимит 429".into()
                                } else {
                                    "Аккаунт".into()
                                }
                            });
                        self.sync_smtc_metadata();
                        self.sync_discord_rpc();
                        let mut tasks = vec![
                            self.enqueue_visible_covers(),
                            self.enqueue_lyrics_for_current(),
                        ];
                        if let Some(id) = self.main_window_id {
                            tasks.push(iced::window::gain_focus(id));
                        }
                        if let Some(tok) = self.auth_config.access_token.clone() {
                            if let Some(eng) = &self.engine {
                                eng.update_token(tok);
                            } else if !self.is_activating_audio
                                && !self.auth_config.soloist_api_key.trim().is_empty()
                            {
                                self.is_activating_audio = true;
                                let key = self.auth_config.soloist_api_key.clone();
                                let proxy = self.auth_config.proxy_url.clone();
                                tasks.push(Task::perform(
                                    async move {
                                        AudioEngine::start(key, proxy, Some(tok)).await.map(Some)
                                    },
                                    Message::AudioReady,
                                ));
                            }
                        }
                        return Task::batch(tasks);
                    }
                    Err(err) => {
                        api::app_log(&format!("ui: WebHydrated ERR: {err}"));
                        self.auth_error = Some(err.clone());
                        if self.auth_config.access_token.is_some() {
                            self.auth_status = "Обновить".into();
                            self.playback_notice = Some(err);
                        } else {
                            self.auth_status = "Не подключено".into();
                            self.show_connect_modal = true;
                        }
                    }
                }
            }
            Message::BackgroundSynced(res) => {
                if let Ok(bundle) = res {
                    let saved_last = self
                        .auth_config
                        .last_track
                        .clone()
                        .or_else(|| bundle.config.last_track.clone());
                    self.auth_config = bundle.config;
                    self.auth_config.last_track = saved_last;
                    self.user_profile = bundle.profile;
                    self.recent_tracks = bundle.recent;
                    self.daily_mixes = bundle.daily_mixes;
                    self.recommended_stations = bundle.recommended_stations;
                    self.featured_playlists = bundle.featured_playlists;
                    self.top_2026 = bundle.top_2026;
                    self.podcast_shows = bundle.shows;
                    for pl in self
                        .recommended_stations
                        .iter()
                        .chain(self.featured_playlists.iter())
                        .chain(self.top_2026.iter())
                    {
                        self.external_playlists
                            .entry(pl.id.clone())
                            .and_modify(|existing| {
                                if existing.tracks.is_empty() && !pl.tracks.is_empty() {
                                    existing.tracks = pl.tracks.clone();
                                }
                            })
                            .or_insert_with(|| pl.clone());
                    }
                    self.top_artists = bundle.top_artists;
                    self.followed_artists = bundle.followed_artists;
                    self.followed_artist_ids = bundle.followed_artist_ids;
                    self.saved_albums = bundle.saved_albums;
                    self.needs_follow_reauth = bundle.needs_follow_reauth;
                    if !bundle.playlists.is_empty() {
                        self.playlists = bundle.playlists;
                    }
                    if let Some(eng) = &self.engine {
                        if let Some(tok) = self.auth_config.access_token.clone() {
                            eng.update_token(tok);
                        }
                    }
                    return self.enqueue_visible_covers();
                }
            }
            Message::AudioReady(res) => {
                self.is_activating_audio = false;
                match res {
                    Ok(Some(engine)) => {
                        api::app_log("audio: Soloist engine ready");
                        if let Some(fresh_tok) = &self.auth_config.access_token {
                            engine.update_token(fresh_tok.clone());
                        }
                        engine.set_volume(self.volume);
                        self.engine = Some(engine);
                    }
                    Ok(None) => {
                        api::app_log("audio: Soloist engine None");
                        self.engine = None;
                    }
                    Err(err) => {
                        api::app_log(&format!("audio: Soloist ERR: {err}"));
                        self.engine = None;
                        self.soloist_status = "Error".into();
                        self.playback_notice = Some(format!("Soloist error: {err}"));
                    }
                }
            }
            Message::PlaylistTracksLoaded(idx, res) => match res {
                Ok(tracks) => {
                    let should_autoplay = self.pending_autoplay_pl == Some(idx) && !tracks.is_empty();
                    if self.pending_autoplay_pl == Some(idx) {
                        self.pending_autoplay_pl = None;
                    }
                    if let Some(pl) = self.playlists.get_mut(idx) {
                        pl.tracks = tracks;
                        let mix_on = self.mix_enabled.contains(&pl.id);
                        let tc = if mix_on { Some(pl.tracks.clone()) } else { None };
                        let mut t = vec![self.enqueue_visible_covers()];
                        if let Some(tracks_copy) = tc {
                            t.push(self.enqueue_features_for_tracks(&tracks_copy));
                        }
                        if should_autoplay {
                            t.push(self.update(Message::PlayFromSource(TrackSource::Playlist(idx, 0))));
                        }
                        return Task::batch(t);
                    }
                }
                Err(err) => {
                    if self.pending_autoplay_pl == Some(idx) {
                        self.pending_autoplay_pl = None;
                    }
                    api::app_log(&format!("ui: PlaylistTracksLoaded ERR (idx={idx}): {err}"));
                    self.playback_notice = Some(err);
                }
            }
            Message::CoverLoaded(res) => {
                if let Ok(loaded) = res {
                    let url = loaded.url;
                    self.loading_covers.remove(&url);
                    self.covers.insert(url.clone(), loaded.full);
                    if let Some(th) = loaded.thumb {
                        self.thumb_covers.insert(url.clone(), th);
                    }
                    if let Some(ch) = loaded.circle {
                        self.circle_covers.insert(url.clone(), ch);
                    }
                    if let Some(bn) = loaded.banner {
                        self.banner_covers.insert(url.clone(), bn);
                    }
                    if let Some(col) = loaded.accent {
                        self.cover_accents.insert(url.clone(), col);
                        for pl in &mut self.playlists {
                            if pl.image_url.as_deref() == Some(url.as_str()) {
                                pl.accent = col;
                            }
                        }
                        for pl in &mut self.daily_mixes {
                            if pl.image_url.as_deref() == Some(url.as_str()) {
                                pl.accent = col;
                            }
                        }
                        for pl in self.external_playlists.values_mut() {
                            if pl.image_url.as_deref() == Some(url.as_str()) {
                                pl.accent = col;
                            }
                        }
                        for al in self.album_details.values_mut() {
                            if al.image_url.as_deref() == Some(url.as_str()) {
                                al.accent = col;
                            }
                        }
                    }
                }
            }
            Message::WindowOpened(id) => {
                self.main_window_id = Some(id);
                let hwnd_task = iced::window::run_with_handle(id, |handle| match handle.as_raw() {
                    RawWindowHandle::Win32(w) => Some(w.hwnd.get() as usize),
                    _ => None,
                })
                .map(Message::WindowHandleReady);
                let max_task = iced::window::get_maximized(id).map(Message::WindowMaximized);
                return Task::batch([hwnd_task, max_task]);
            }
            Message::WindowDrag => {
                let now = Instant::now();
                let is_double = self
                    .last_titlebar_click
                    .is_some_and(|prev| now.saturating_duration_since(prev).as_millis() <= 350);
                self.last_titlebar_click = if is_double { None } else { Some(now) };
                if let Some(id) = self.main_window_id {
                    if is_double {
                        self.window_maximized = !self.window_maximized;
                        return iced::window::toggle_maximize(id);
                    }
                    return iced::window::drag(id);
                }
            }
            Message::WindowMinimize => {
                if let Some(id) = self.main_window_id {
                    return iced::window::minimize(id, true);
                }
            }
            Message::WindowToggleMaximize => {
                if let Some(id) = self.main_window_id {
                    self.window_maximized = !self.window_maximized;
                    return iced::window::toggle_maximize(id);
                }
            }
            Message::WindowClose => {
                if let Some(id) = self.main_window_id {
                    return iced::window::close(id);
                }
            }
            Message::WindowResized(id) => {
                if self.main_window_id.is_none() || self.main_window_id == Some(id) {
                    self.main_window_id = Some(id);
                    return iced::window::get_maximized(id).map(Message::WindowMaximized);
                }
            }
            Message::WindowMaximized(maxed) => {
                self.window_maximized = maxed;
            }
            Message::WindowHandleReady(Some(hwnd)) => {
                if self.media_keys.is_none() {
                    let (tx, rx) = mpsc::unbounded_channel();
                    if let Some(bridge) = MediaKeysBridge::start(hwnd, tx) {
                        self.media_keys = Some(bridge);
                        if let Ok(mut guard) = self.media_key_rx.try_lock() {
                            *guard = Some(rx);
                        }
                        self.sync_smtc_metadata();
                        self.sync_discord_rpc();
                    }
                }
            }
            Message::WindowHandleReady(None) => {}
            Message::MediaKey(action) => match action {
                MediaKeyAction::Play => {
                    if !self.is_playing {
                        return self.update(Message::TogglePlay);
                    }
                }
                MediaKeyAction::Pause => {
                    if self.is_playing {
                        return self.update(Message::TogglePlay);
                    }
                }
                MediaKeyAction::Toggle => return self.update(Message::TogglePlay),
                MediaKeyAction::Next => return self.update(Message::NextTrack),
                MediaKeyAction::Previous => return self.update(Message::PrevTrack),
                MediaKeyAction::SeekSecs(s) => return self.update(Message::Seek(s)),
            },
            Message::AudioEvent(ev) => match ev {
                AudioUiEvent::Status(s) => {
                    self.soloist_status = s.clone();
                    self.playback_notice = Some(s);
                }
                AudioUiEvent::NeedsPairing(dev) => {
                    self.soloist_status = format!("Pair '{dev}' once in Spotify");
                    self.playback_notice = Some(format!(
                        "1-time pairing: open Spotify once (phone/PC) & select '{dev}' in Devices — then close Spotify forever!"
                    ));
                }
                AudioUiEvent::Ready(ver) => {
                    self.soloist_status = format!("Active (Soloist {ver})");
                    self.playback_notice = None;
                    if let Some(eng) = &self.engine {
                        eng.set_volume(if self.muted { 0.0 } else { self.volume });
                    }
                }
                AudioUiEvent::ProcessId(pid) => {
                    if let Some(dsp) = &self.mix_dsp {
                        dsp.attach_soloist_pid(pid);
                    }
                }
                AudioUiEvent::Playing(pos) => {
                    let was_paused = !self.is_playing;
                    self.is_playing = true;
                    self.position_secs = pos;
                    self.last_tick_at = Some(Instant::now());
                    self.playback_notice = None;
                    if let Some(pending) = self.pending_seek_secs.take() {
                        self.position_secs = pending;
                        if let Some(eng) = &self.engine {
                            eng.seek_secs(pending);
                        }
                    }
                    if let Some(dsp) = &self.mix_dsp {
                        dsp.notify_track_b_started();
                    }
                    let expected_video = self.video_anchor_pos
                        + self
                            .video_anchor_at
                            .map(|t| t.elapsed().as_secs_f32())
                            .unwrap_or(0.0);
                    if self.route == Route::Video
                        && (was_paused || (self.position_secs - expected_video).abs() > 1.8)
                    {
                        self.resync_video_stream();
                    }
                    if let Some(mk) = &self.media_keys {
                        mk.update_playback(true, self.position_secs);
                    }
                    self.sync_discord_rpc();
                }
                AudioUiEvent::Paused(pos) => {
                    self.is_playing = false;
                    self.position_secs = pos;
                    if let Some(dsp) = &self.mix_dsp {
                        dsp.clear_fx();
                    }
                    if let Some(mk) = &self.media_keys {
                        mk.update_playback(false, pos);
                    }
                    self.sync_discord_rpc();
                }
                AudioUiEvent::TrackChanged(mut tr) => {
                    if let Some(liked_pl) = self.playlists.first() {
                        if let Some(found) = liked_pl.tracks.iter().find(|t| t.id == tr.id) {
                            tr.liked = found.liked;
                        }
                    }
                    let changed = self.now_playing.as_ref().map(|c| &c.id) != Some(&tr.id);
                    if changed {
                        if !tr.id.is_empty() {
                            self.auth_config.last_track = Some(tr.clone());
                            let _ = self.auth_config.save();
                        }
                        self.now_playing = Some(tr);
                        self.position_secs = 0.0;
                        self.last_tick_at = Some(Instant::now());
                        self.last_lyric_active = None;
                        self.lyric_offset_secs = 0.0;
                        self.lyrics_scroll_y = 0.0;
                        self.video_seek_secs = 0.0;
                        self.video_anchor_pos = 0.0;
                        self.video_anchor_at = Some(Instant::now());
                        self.video_stream_gen = self.video_stream_gen.wrapping_add(1);
                        self.crossfade_triggered_id = None;
                        self.sync_smtc_metadata();
                        self.sync_discord_rpc();
                        let covers = self.enqueue_visible_covers();
                        let lyrics = self.enqueue_lyrics_for_current();
                        let vid = if self.route == Route::Video {
                            self.enqueue_video_for_current()
                        } else {
                            self.video_info = None;
                            self.video_frame = None;
                            Task::none()
                        };
                        return Task::batch([covers, lyrics, vid]);
                    }
                }
                AudioUiEvent::EndOfTrack => {
                    if self.repeat_mode == 2 {
                        if let Some(tr) = &self.now_playing {
                            if let Some(engine) = &self.engine {
                                engine.load_and_play(&tr.id);
                            }
                        }
                    } else {
                        return self.update(Message::NextTrack);
                    }
                }
                AudioUiEvent::Error(msg) => {
                    self.is_playing = false;
                    self.playback_notice = Some(msg);
                }
            },
            Message::NoOp => {}
        }
        Task::none()
    }
}

async fn load_any_playlist_tracks(
    token: String,
    proxy: String,
    pl_id: String,
    title_hint: String,
) -> Result<Vec<Track>, String> {
    api::fetch_playlist_tracks(&token, &proxy, &pl_id, &title_hint).await
}

async fn hydrate_web_api(cfg: AuthConfig) -> Result<WebBundle, String> {
    api::app_log("hydrate: start ensure_valid_token");
    let valid = api::ensure_valid_token(cfg).await.map_err(|e| {
        api::app_log(&format!("hydrate: ensure_valid_token ERR: {e}"));
        e
    })?;
    let token = valid
        .access_token
        .clone()
        .ok_or_else(|| "Missing access token".to_string())?;
    let proxy = valid.proxy_url.clone();

    // Wave 1 (sequential, gentle spacing, hard 15s bound): profile then library
    api::app_log("hydrate: wave1 start (profile -> library)");
    let wave1 = tokio::time::timeout(Duration::from_secs(15), async {
        let profile_res = api::fetch_user_profile(&token, &proxy).await;
        let lib_res = if api::is_rate_limited() {
            Err(format!(
                "Spotify API вернул 429 (cooldown {} сек). Подробности в rustify.log.",
                api::rate_limit_remaining_secs()
            ))
        } else {
            tokio::time::sleep(Duration::from_millis(150)).await;
            api::fetch_library(&token, &proxy).await
        };
        (lib_res, profile_res)
    })
    .await
    .map_err(|_| {
        let msg = "Таймаут загрузки Spotify API (проверьте VPN или прокси).".to_string();
        api::app_log(&format!("hydrate: wave1 TIMEOUT: {msg}"));
        msg
    })?;
    let (lib_res, profile_res) = wave1;
    api::app_log(&format!(
        "hydrate: wave1 done lib_ok={} profile_ok={}",
        lib_res.is_ok(),
        profile_res.is_ok()
    ));

    let playlists = match &lib_res {
        Ok(pl) => pl.clone(),
        Err(err) => {
            api::app_log(&format!("hydrate: lib ERR: {err}"));
            match &profile_res {
                Ok(_) => Vec::new(),
                Err(perr) => return Err(perr.clone()),
            }
        }
    };
    let hit_rate_limit = api::is_rate_limited()
        || lib_res
            .as_ref()
            .err()
            .is_some_and(|e| e.contains("429"))
        || profile_res
            .as_ref()
            .err()
            .is_some_and(|e| e.contains("429"));

    // Wave 2 + Mixes (hard 9s bound; skipped if wave1 hit 429)
    let (recent, top_only, followed, needs_follow_reauth, saved_albums) = if hit_rate_limit {
        api::app_log("hydrate: skipping wave2 due to 429");
        (Vec::new(), Vec::new(), Vec::new(), false, Vec::new())
    } else {
        api::app_log("hydrate: wave2 start");
        match tokio::time::timeout(Duration::from_secs(9), async {
            let (recent_res, top_artists_res) = tokio::join!(
                api::fetch_recent_tracks(&token, &proxy),
                api::fetch_top_artists(&token, &proxy),
            );
            let (followed_res, saved_albums) = tokio::join!(
                api::fetch_followed_artists(&token, &proxy),
                api::fetch_saved_albums(&token, &proxy),
            );
            (recent_res, top_artists_res, followed_res, saved_albums)
        })
        .await
        {
            Ok((recent_res, top_artists_res, (followed, needs_reauth), saved_albums)) => (
                recent_res.unwrap_or_default(),
                top_artists_res.unwrap_or_default(),
                followed,
                needs_reauth,
                saved_albums,
            ),
            Err(_) => {
                api::app_log("hydrate: wave2 TIMEOUT (continuing with wave1 data)");
                (Vec::new(), Vec::new(), Vec::new(), false, Vec::new())
            }
        }
    };

    let followed_artist_ids: HashSet<String> = followed.iter().map(|a| a.id.clone()).collect();
    let followed_artists = followed.clone();
    // Put real server-ranked top artists first so Home / Mixes / Stations mirror actual listening
    let mut merged_artists = top_only;
    for ar in followed {
        if !merged_artists.iter().any(|existing| existing.id == ar.id) {
            merged_artists.push(ar);
        }
    }

    let liked_tracks = playlists
        .first()
        .map(|p| p.tracks.as_slice())
        .unwrap_or(&[]);
    let home_content = if hit_rate_limit {
        api::PersonalizedHomeContent::default()
    } else {
        tokio::time::timeout(
            Duration::from_secs(11),
            api::build_personalized_home(
                &token,
                &proxy,
                liked_tracks,
                &recent,
                &merged_artists,
                &playlists,
            ),
        )
        .await
        .unwrap_or_else(|_| {
            api::app_log("hydrate: personalized home TIMEOUT");
            api::PersonalizedHomeContent::default()
        })
    };
    api::app_log(&format!(
        "hydrate: complete playlists={} mixes={} stations={} featured={} shows={} top2026={}",
        playlists.len(),
        home_content.daily_mixes.len(),
        home_content.recommended_stations.len(),
        home_content.featured_playlists.len(),
        home_content.shows.len(),
        home_content.top_2026.is_some(),
    ));

    Ok(WebBundle {
        config: valid,
        playlists,
        daily_mixes: home_content.daily_mixes,
        recommended_stations: home_content.recommended_stations,
        featured_playlists: home_content.featured_playlists,
        top_2026: home_content.top_2026,
        shows: home_content.shows,
        top_artists: merged_artists,
        followed_artists,
        followed_artist_ids,
        saved_albums,
        needs_follow_reauth,
        rate_limited: hit_rate_limit,
        profile: profile_res.ok(),
        recent,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app_with_lyrics(title: &str, artist: &str, dur: u32, lrc_raw: &str) -> App {
        let lines = api::parse_lrc_lines(lrc_raw);
        let track = Track {
            id: "test-id".into(),
            title: title.into(),
            artist: artist.into(),
            artist_id: None,
            album: "Album".into(),
            album_id: None,
            duration_secs: dur,
            liked: false,
            cover_url: None,
        };
        App {
            playlists: Vec::new(),
            daily_mixes: Vec::new(),
            recommended_stations: Vec::new(),
            featured_playlists: Vec::new(),
            top_2026: None,
            podcast_shows: Vec::new(),
            pending_autoplay_pl: None,
            top_artists: Vec::new(),
            followed_artists: Vec::new(),
            followed_artist_ids: HashSet::new(),
            saved_albums: Vec::new(),
            needs_follow_reauth: false,
            recent_tracks: Vec::new(),
            external_playlists: HashMap::new(),
            artist_details: HashMap::new(),
            album_details: HashMap::new(),
            user_profile: None,
            route: Route::Lyrics,
            history: Vec::new(),
            forward_history: Vec::new(),
            library_filter: LibraryFilter::All,
            library_search: String::new(),
            home_filter: HomeFilter::All,
            sidebar_collapsed: false,
            right_panel: RightPanel::NowPlaying,
            search_query: String::new(),
            search_seq: 0,
            search_result: CatalogSearchResult::default(),
            search_error: None,
            is_searching: false,
            lyrics: Some(LyricsData {
                track_key: format!("{artist}|{title}"),
                synced: true,
                word_synced: false,
                lines,
            }),
            lyrics_loading: false,
            lyrics_scroll_id: scrollable::Id::unique(),
            last_lyric_active: None,
            lyric_reveal_t: 0.0,
            lyric_offset_secs: 0.0,
            lyrics_scroll_y: 0.0,
            video_info: None,
            video_loading: false,
            video_frame: None,
            video_seek_secs: 0.0,
            video_stream_gen: 0,
            video_anchor_pos: 0.0,
            video_anchor_at: None,
            mix_enabled: HashSet::new(),
            mix_transitions: HashMap::new(),
            editing_transition: None,
            draft_transition: MixTransition::default(),
            track_features: HashMap::new(),
            fetching_features: HashSet::new(),
            mix_active_progress: None,
            mix_in_curve: None,
            mix_dsp: None,
            mix_standard_key: false,
            main_window_id: None,
            window_maximized: false,
            last_titlebar_click: None,
            show_dev_settings: false,
            setup_step: 0,
            setup_notice: None,
            hovered_track_row: None,
            hovered_card_key: None,
            anim_tick: 0,
            last_tick_at: None,
            animated_accent: theme::SpotifyPalette::HOME_HEADER_ACCENT,
            route_anim_t: 1.0,
            lightbox_anim_t: 1.0,
            covers: HashMap::new(),
            thumb_covers: HashMap::new(),
            circle_covers: HashMap::new(),
            banner_covers: HashMap::new(),
            cover_accents: HashMap::new(),
            loading_covers: HashSet::new(),
            auth_config: AuthConfig::default(),
            client_id_input: String::new(),
            proxy_input: String::new(),
            soloist_key_input: String::new(),
            login_callback_input: String::new(),
            pending_pkce_verifier: None,
            login_seq: 0,
            cover_lightbox: None,
            show_connect_modal: false,
            auth_status: String::new(),
            soloist_status: String::new(),
            auth_error: None,
            playback_notice: None,
            is_connecting: false,
            is_activating_audio: false,
            engine: None,
            media_keys: None,
            discord_rpc: None,
            media_key_rx: std::sync::Arc::new(tokio::sync::Mutex::new(None)),
            now_playing: Some(track),
            active_source: None,
            is_playing: true,
            shuffle: false,
            repeat_mode: 0,
            position_secs: 0.0,
            volume: 75.0,
            muted: false,
            pre_mute_volume: 75.0,
            crossfade_secs: 0,
            crossfade_fade_in_rem: 0.0,
            crossfade_triggered_id: None,
            pending_seek_secs: None,
        }
    }

    #[test]
    fn subliminal_and_zemlya_lyrics_view_never_panics() {
        let subliminal_lrc = "\
[00:13.85] Flashing pictures on my screen\n\
[00:18.08] Shown too quickly to be seen\n\
[00:49.03] Flashing pictures on the screen\n\
[00:50.51] Shown too quickly to be seen\n\
[00:51.22] Doesn't register in the conscious mind\n\
[00:54.39] Danger! (Nightmare!)\n\
[00:54.97] Doomsday! (Nightmare!)\n\
[00:55.75] Murder! (Nightmare!)\n\
[00:56.29] Nightmare! Nightmare!\n\
[02:53.35] They're fucking with me subliminally\n\
[02:59.64] \n";

        let mut app = test_app_with_lyrics("Subliminal", "Suicidal Tendencies", 188, subliminal_lrc);
        let mut t = 0.0_f32;
        while t <= 188.0 {
            app.position_secs = t;
            let _ = app.update(Message::AnimTick);
            let _ = app.view();
            t += 0.25;
        }

        let zemlya_lrc = "\
[00:39.98] Спи, я завтра зайду за тобою после семи.\n\
[00:52.06] Я зимнее солнце, и я появляюсь всё реже и реже.\n\
[01:25.54] Хэ-эй, Земля\n\
[01:34.90] Залей меня\n\
[01:42.25] \n\
[01:44.58] Снегом талым.\n\
[01:53.24] Такая любовь убьёт мир.\n\
[01:59.01] \n\
[03:35.22] \n";
        let mut app2 = test_app_with_lyrics("Земля", "Masha i Medvedi", 307, zemlya_lrc);
        let mut t2 = 0.0_f32;
        while t2 <= 240.0 {
            app2.position_secs = t2;
            let _ = app2.update(Message::AnimTick);
            let _ = app2.view();
            t2 += 0.5;
        }

        // Also verify animated lyrics inside Video mode and Spotify login screen
        app2.route = Route::Video;
        app2.position_secs = 42.0;
        let _ = app2.update(Message::AnimTick);
        let _ = app2.view();

        app2.show_connect_modal = true;
        app2.show_dev_settings = true;
        let _ = app2.view();
    }
}
