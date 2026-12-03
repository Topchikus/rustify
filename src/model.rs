use iced::Color;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub artist_id: Option<String>,
    pub album: String,
    pub album_id: Option<String>,
    pub duration_secs: u32,
    pub liked: bool,
    pub cover_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub owner: String,
    pub description: String,
    pub image_url: Option<String>,
    pub accent: Color,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone)]
pub struct ArtistSummary {
    pub id: String,
    pub name: String,
    pub image_url: Option<String>,
    pub followers: u64,
    pub genres: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct AlbumSummary {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub release_year: String,
    pub image_url: Option<String>,
    pub accent: Color,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Default)]
pub struct UserProfile {
    pub display_name: String,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ShowSummary {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub description: String,
    pub image_url: Option<String>,
    pub external_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    Home,
    ForYou,
    Search,
    Lyrics,
    Video,
    Mix(usize),
    Playlist(usize),
    ExternalPlaylist(String),
    Artist(String),
    Album(String),
}

#[derive(Debug, Clone, Default)]
pub struct LyricSyllable {
    pub start_secs: f32,
    pub end_secs: f32,
    pub text: String,
}

#[derive(Debug, Clone, Default)]
pub struct LyricLine {
    pub time_secs: Option<f32>,
    pub end_secs: Option<f32>,
    pub text: String,
    pub syllables: Vec<LyricSyllable>,
}

#[derive(Debug, Clone, Default)]
pub struct LyricsData {
    pub track_key: String,
    pub synced: bool,
    pub word_synced: bool,
    pub lines: Vec<LyricLine>,
}

impl LyricsData {
    pub fn scroll_index(&self, pos_secs: f32) -> Option<usize> {
        if !self.synced || self.lines.is_empty() {
            return None;
        }
        let target = pos_secs + 0.06;
        let mut active = None;
        for (i, line) in self.lines.iter().enumerate() {
            if let Some(t) = line.time_secs {
                if t <= target {
                    active = Some(i);
                } else {
                    break;
                }
            }
        }
        active
    }

    pub fn active_index(&self, pos_secs: f32) -> Option<usize> {
        let idx = self.scroll_index(pos_secs)?;
        if let Some(end) = self.lines[idx].end_secs {
            // Respect explicit LRC instrumental pause markers so finished lines dim out
            let next_start = self
                .lines
                .get(idx + 1)
                .and_then(|l| l.time_secs)
                .unwrap_or(f32::INFINITY);
            if pos_secs > end + 0.15 && next_start - end >= 2.0 {
                return None;
            }
        }
        Some(idx)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryFilter {
    All,
    Playlists,
    Artists,
    Albums,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeFilter {
    All,
    ForYou,
    Music,
    Podcasts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightPanel {
    None,
    NowPlaying,
    Queue,
    MixEditor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MixPreset {
    Auto,
    Fade,
    Rise,
    Blend,
    Slam,
    Wave,
    Melt,
}

impl MixPreset {
    pub fn label(self) -> &'static str {
        match self {
            MixPreset::Auto => "Авто",
            MixPreset::Fade => "Затухание",
            MixPreset::Rise => "Нарастание",
            MixPreset::Blend => "Синтез",
            MixPreset::Slam => "Удар",
            MixPreset::Wave => "Вейв",
            MixPreset::Melt => "Растворение",
        }
    }
}

fn default_fx_effect() -> String {
    "Эхо ½".into()
}

fn default_loop_mode() -> String {
    "Нет".into()
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MixTransition {
    pub preset: MixPreset,
    pub bars: u8,
    pub volume_curve: String,
    pub eq_mode: String,
    pub filter_mode: String,
    #[serde(default = "default_fx_effect")]
    pub fx_effect: String,
    #[serde(default = "default_loop_mode")]
    pub loop_mode: String,
    #[serde(default)]
    pub out_trim_secs: u16,
    #[serde(default)]
    pub in_skip_secs: u16,
}

impl Default for MixTransition {
    fn default() -> Self {
        Self {
            preset: MixPreset::Auto,
            bars: 4,
            volume_curve: "Перекрытие".into(),
            eq_mode: "Замена баса в центре".into(),
            filter_mode: "Выход через НЧ-фильтр".into(),
            fx_effect: "Эхо ½".into(),
            loop_mode: "Луп 4 доли".into(),
            out_trim_secs: 12,
            in_skip_secs: 14,
        }
    }
}

impl MixTransition {
    pub fn apply_preset(&mut self, preset: MixPreset) {
        self.preset = preset;
        match preset {
            MixPreset::Auto => {
                self.bars = 4;
                self.volume_curve = "Перекрытие".into();
                self.eq_mode = "Замена баса в центре".into();
                self.filter_mode = "Выход через НЧ-фильтр".into();
                self.fx_effect = "Эхо ½".into();
                self.loop_mode = "Луп 4 доли".into();
                self.out_trim_secs = 12;
                self.in_skip_secs = 14;
            }
            MixPreset::Fade => {
                self.bars = 4;
                self.volume_curve = "Плавный переход".into();
                self.eq_mode = "Трёхполосное затухание".into();
                self.filter_mode = "Нет".into();
                self.fx_effect = "Нет".into();
                self.loop_mode = "Нет".into();
                self.out_trim_secs = 8;
                self.in_skip_secs = 4;
            }
            MixPreset::Rise => {
                self.bars = 8;
                self.volume_curve = "Нарастание + быстрый выход".into();
                self.eq_mode = "Плавный срез баса".into();
                self.filter_mode = "Выход через ВЧ-фильтр".into();
                self.fx_effect = "Шум + затухание".into();
                self.loop_mode = "Луп 2 доли".into();
                self.out_trim_secs = 15;
                self.in_skip_secs = 18;
            }
            MixPreset::Blend => {
                self.bars = 8;
                self.volume_curve = "Перекрытие".into();
                self.eq_mode = "Замена баса в центре".into();
                self.filter_mode = "Вход и выход НЧ".into();
                self.fx_effect = "Эхо ¾".into();
                self.loop_mode = "Луп 4 доли".into();
                self.out_trim_secs = 16;
                self.in_skip_secs = 16;
            }
            MixPreset::Slam => {
                self.bars = 2;
                self.volume_curve = "Резкий переход".into();
                self.eq_mode = "Резкий срез баса".into();
                self.filter_mode = "Выход через ВЧ-фильтр".into();
                self.fx_effect = "Дилей ½".into();
                self.loop_mode = "Сокращение вдвое".into();
                self.out_trim_secs = 10;
                self.in_skip_secs = 24;
            }
            MixPreset::Wave => {
                self.bars = 8;
                self.volume_curve = "Быстрый вход + медленный выход".into();
                self.eq_mode = "Замена баса в начале".into();
                self.filter_mode = "Выход через НЧ-фильтр".into();
                self.fx_effect = "Эхо 1".into();
                self.loop_mode = "Луп 4 доли".into();
                self.out_trim_secs = 16;
                self.in_skip_secs = 12;
            }
            MixPreset::Melt => {
                self.bars = 8;
                self.volume_curve = "Перекрытие".into();
                self.eq_mode = "Трёхполосное затухание".into();
                self.filter_mode = "Вход и выход НЧ".into();
                self.fx_effect = "Реверберация".into();
                self.loop_mode = "Луп 2 доли".into();
                self.out_trim_secs = 14;
                self.in_skip_secs = 10;
            }
        }
    }

    pub fn smart_for_pair(a: &TrackMixFeatures, b: &TrackMixFeatures) -> Self {
        let mut t = Self::default();
        let (compat, _) = harmonic_compatibility(a, b);
        if b.energy > a.energy + 0.16 {
            t.apply_preset(MixPreset::Rise);
        } else if compat >= 2 && a.bpm >= 118 {
            t.apply_preset(MixPreset::Blend);
        } else if compat >= 2 {
            t.apply_preset(MixPreset::Wave);
        } else if compat == 1 && b.bpm > a.bpm + 18 {
            t.apply_preset(MixPreset::Slam);
        } else if compat == 1 {
            t.apply_preset(MixPreset::Melt);
        } else {
            t.apply_preset(MixPreset::Fade);
        }
        t
    }

    pub fn overlap_secs(&self, bpm: u16) -> f32 {
        let beats = (self.bars as f32) * 4.0;
        let secs = beats * 60.0 / (bpm.max(70) as f32);
        secs.clamp(2.5, 14.0)
    }

    /// Outgoing track gain at transition progress u in [0.0, 1.0]
    pub fn out_gain(&self, u: f32) -> f32 {
        let u = u.clamp(0.0, 1.0);
        match self.volume_curve.as_str() {
            "Плавный переход" | "Плавное" => 1.0 - u,
            "Нарастание + быстрый выход" | "Нарастание" => (1.0 - u * u * 0.88).clamp(0.05, 1.0),
            "Быстрый вход + медленный выход" => (1.0 - u.powf(1.5)).clamp(0.05, 1.0),
            "Резкий переход" | "Резкое" => {
                if u < 0.72 {
                    1.0 - u * 0.12
                } else {
                    (1.0 - (u - 0.72) / 0.28).clamp(0.04, 1.0)
                }
            }
            _ => ((1.0 - u) * std::f32::consts::FRAC_PI_2).sin().clamp(0.04, 1.0),
        }
    }

    /// Incoming track gain at entry progress u in [0.0, 1.0]
    pub fn in_gain(&self, u: f32) -> f32 {
        let u = u.clamp(0.0, 1.0);
        match self.volume_curve.as_str() {
            "Плавный переход" | "Плавное" => u.clamp(0.08, 1.0),
            "Нарастание + быстрый выход" | "Нарастание" => (0.25 + 0.75 * u * u).clamp(0.15, 1.0),
            "Быстрый вход + медленный выход" => (0.35 + 0.65 * u.sqrt()).clamp(0.20, 1.0),
            "Резкий переход" | "Резкое" => {
                if u < 0.22 {
                    0.50 + u * 2.2
                } else {
                    1.0
                }
            }
            _ => (u * std::f32::consts::FRAC_PI_2).sin().clamp(0.12, 1.0),
        }
    }
}

#[derive(Debug, Clone)]
pub struct TrackMixFeatures {
    pub bpm: u16,
    pub camelot_num: u8,
    pub camelot_is_major: bool,
    pub camelot: String,
    pub key_color: Color,
    pub energy: f32,
    pub is_real: bool,
}

impl TrackMixFeatures {
    pub fn key_label(&self, standard: bool) -> String {
        if !standard {
            return self.camelot.clone();
        }
        let s = match (self.camelot_num, self.camelot_is_major) {
            (8, true) => "C",
            (3, true) => "C#",
            (10, true) => "D",
            (5, true) => "Eb",
            (12, true) => "E",
            (7, true) => "F",
            (2, true) => "F#",
            (9, true) => "G",
            (4, true) => "Ab",
            (11, true) => "A",
            (6, true) => "Bb",
            (1, true) => "B",
            (5, false) => "Cm",
            (12, false) => "C#m",
            (7, false) => "Dm",
            (2, false) => "Ebm",
            (9, false) => "Em",
            (4, false) => "Fm",
            (11, false) => "F#m",
            (6, false) => "Gm",
            (1, false) => "Abm",
            (8, false) => "Am",
            (3, false) => "Bbm",
            _ => "Bm",
        };
        s.to_string()
    }
}

pub fn camelot_from_spotify(key: i32, mode: i32) -> (u8, bool, String, Color) {
    let is_major = mode == 1;
    let num: u8 = if is_major {
        match key.rem_euclid(12) {
            0 => 8,
            1 => 3,
            2 => 10,
            3 => 5,
            4 => 12,
            5 => 7,
            6 => 2,
            7 => 9,
            8 => 4,
            9 => 11,
            10 => 6,
            _ => 1,
        }
    } else {
        match key.rem_euclid(12) {
            0 => 5,
            1 => 12,
            2 => 7,
            3 => 2,
            4 => 9,
            5 => 4,
            6 => 11,
            7 => 6,
            8 => 1,
            9 => 8,
            10 => 3,
            _ => 10,
        }
    };
    let letter = if is_major { 'B' } else { 'A' };
    let label = format!("{num}{letter}");
    let col = camelot_color(num);
    (num, is_major, label, col)
}

fn camelot_color(num: u8) -> Color {
    match num % 6 {
        0 => Color::from_rgb(0.28, 0.74, 0.88),
        1 => Color::from_rgb(0.88, 0.46, 0.44),
        2 => Color::from_rgb(0.92, 0.64, 0.30),
        3 => Color::from_rgb(0.26, 0.82, 0.56),
        4 => Color::from_rgb(0.45, 0.64, 0.96),
        _ => Color::from_rgb(0.74, 0.52, 0.90),
    }
}

pub fn fallback_mix_features(track: &Track) -> TrackMixFeatures {
    let mut h: u64 = 0x9e37_79b9_7f4a_7c15;
    for b in track.id.bytes().chain(track.title.bytes()) {
        h = h.wrapping_mul(0x100_0000_01b3).wrapping_add(b as u64);
    }
    let bpm = 92 + ((h % 72) as u16);
    let camelot_num = (((h >> 8) % 12) + 1) as u8;
    let camelot_is_major = ((h >> 16) & 1) == 1;
    let camelot = format!("{camelot_num}{}", if camelot_is_major { 'B' } else { 'A' });
    let energy = 0.45 + (((h >> 24) % 45) as f32) / 100.0;
    TrackMixFeatures {
        bpm,
        camelot_num,
        camelot_is_major,
        camelot,
        key_color: camelot_color(camelot_num),
        energy,
        is_real: false,
    }
}

pub fn harmonic_compatibility(a: &TrackMixFeatures, b: &TrackMixFeatures) -> (u8, &'static str) {
    let diff = a.camelot_num.abs_diff(b.camelot_num);
    let wheel_dist = diff.min(12 - diff);
    let key_compat = (a.camelot_num == b.camelot_num)
        || (wheel_dist <= 1 && a.camelot_is_major == b.camelot_is_major);

    let ba = a.bpm as f32;
    let bb = b.bpm as f32;
    let ratio_direct = ((ba - bb).abs() / ba.max(1.0)).min((ba - bb).abs() / bb.max(1.0));
    let ratio_half = ((ba * 2.0 - bb).abs() / bb.max(1.0)).min((bb * 2.0 - ba).abs() / ba.max(1.0));
    let bpm_close = ratio_direct <= 0.08 || ratio_half <= 0.08;
    let bpm_mid = ratio_direct <= 0.16;

    if key_compat && bpm_close {
        (2, "Гармонично")
    } else if key_compat || bpm_close {
        (1, "Близко")
    } else if bpm_mid {
        (1, "Средний переход")
    } else {
        (0, "Контраст")
    }
}

fn transition_cost(a: &TrackMixFeatures, b: &TrackMixFeatures) -> f32 {
    let diff = a.camelot_num.abs_diff(b.camelot_num);
    let wheel_dist = diff.min(12 - diff) as f32;
    let key_cost = if a.camelot_num == b.camelot_num && a.camelot_is_major == b.camelot_is_major {
        0.0
    } else if a.camelot_num == b.camelot_num || (wheel_dist <= 1.0 && a.camelot_is_major == b.camelot_is_major) {
        0.5
    } else {
        wheel_dist * 1.6 + if a.camelot_is_major == b.camelot_is_major { 0.0 } else { 1.5 }
    };
    let ba = a.bpm as f32;
    let bb = b.bpm as f32;
    let bpm_diff = (ba - bb).abs().min((ba * 2.0 - bb).abs()).min((bb * 2.0 - ba).abs());
    let energy_diff = (a.energy - b.energy).abs() * 12.0;
    (bpm_diff * 0.25) + key_cost * 3.0 + energy_diff
}

pub fn smart_order_for_mix(
    tracks: &mut Vec<Track>,
    feats: &std::collections::HashMap<String, TrackMixFeatures>,
) {
    if tracks.len() < 3 {
        return;
    }
    let feat_of = |t: &Track| -> TrackMixFeatures {
        feats.get(&t.id).cloned().unwrap_or_else(|| fallback_mix_features(t))
    };

    let mut remaining = std::mem::take(tracks);
    // Start with highest-compatibility / mid-energy opener
    let mut ordered = Vec::with_capacity(remaining.len());
    let first = remaining.remove(0);
    let mut cur_feat = feat_of(&first);
    ordered.push(first);

    while !remaining.is_empty() {
        let mut best_idx = 0usize;
        let mut best_cost = f32::INFINITY;
        for (i, cand) in remaining.iter().enumerate() {
            let c_feat = feat_of(cand);
            let cost = transition_cost(&cur_feat, &c_feat);
            if cost < best_cost {
                best_cost = cost;
                best_idx = i;
            }
        }
        let chosen = remaining.remove(best_idx);
        cur_feat = feat_of(&chosen);
        ordered.push(chosen);
    }
    *tracks = ordered;
}

#[derive(Debug, Clone, Default)]
pub struct CatalogSearchResult {
    pub query: String,
    pub tracks: Vec<Track>,
    pub artists: Vec<ArtistSummary>,
    pub albums: Vec<AlbumSummary>,
    pub playlists: Vec<Playlist>,
}

pub fn format_duration(secs: u32) -> String {
    let mins = secs / 60;
    let rem = secs % 60;
    format!("{mins}:{rem:02}")
}

pub fn format_total_duration(tracks: &[Track]) -> String {
    let total: u32 = tracks.iter().map(|t| t.duration_secs).sum();
    let hours = total / 3600;
    let mins = (total % 3600) / 60;
    if hours > 0 {
        format!("{hours} ч {mins} мин")
    } else {
        format!("{mins} мин")
    }
}

pub fn browse_categories() -> Vec<(&'static str, Color)> {
    vec![
        ("Музыка", Color::from_rgb(0.86, 0.08, 0.55)),
        ("Подкасты", Color::from_rgb(0.0, 0.39, 0.31)),
        ("Для вас", Color::from_rgb(0.12, 0.20, 0.39)),
        ("Новинки", Color::from_rgb(0.91, 0.07, 0.36)),
        ("Поп", Color::from_rgb(0.08, 0.54, 0.03)),
        ("Хип-хоп", Color::from_rgb(0.74, 0.38, 0.0)),
        ("Рок", Color::from_rgb(0.91, 0.07, 0.36)),
        ("Электроника", Color::from_rgb(0.84, 0.29, 0.13)),
        ("Чилл", Color::from_rgb(0.45, 0.25, 0.65)),
        ("Фокус", Color::from_rgb(0.31, 0.22, 0.31)),
        ("Инди", Color::from_rgb(0.91, 0.07, 0.36)),
        ("Спорт", Color::from_rgb(0.47, 0.47, 0.47)),
    ]
}

pub fn sample_playlists() -> Vec<Playlist> {
    vec![Playlist {
        id: "liked".into(),
        name: "Любимые треки".into(),
        owner: "Вы".into(),
        description: "Ваши любимые треки в Spotify".into(),
        image_url: None,
        accent: Color::from_rgb(80.0 / 255.0, 56.0 / 255.0, 160.0 / 255.0),
        tracks: Vec::new(),
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camelot_and_compatibility_work() {
        let (n1, m1, k1, _) = camelot_from_spotify(7, 1); // G major -> 9B
        let (n2, m2, k2, _) = camelot_from_spotify(2, 1); // D major -> 10B
        assert_eq!(k1, "9B");
        assert_eq!(k2, "10B");
        let a = TrackMixFeatures {
            bpm: 100,
            camelot_num: n1,
            camelot_is_major: m1,
            camelot: k1,
            key_color: Color::WHITE,
            energy: 0.7,
            is_real: true,
        };
        let b = TrackMixFeatures {
            bpm: 103,
            camelot_num: n2,
            camelot_is_major: m2,
            camelot: k2,
            key_color: Color::WHITE,
            energy: 0.75,
            is_real: true,
        };
        assert_eq!(harmonic_compatibility(&a, &b).0, 2);
    }

    #[test]
    fn old_mix_transition_json_deserializes_cleanly() {
        let raw = r#"{"preset":"Fade","bars":4,"volume_curve":"Плавное","eq_mode":"Ровно","filter_mode":"Выкл"}"#;
        let parsed: MixTransition = serde_json::from_str(raw).unwrap();
        assert_eq!(parsed.out_trim_secs, 0);
        assert_eq!(parsed.in_skip_secs, 0);
        assert!(parsed.out_gain(0.5) > 0.4 && parsed.out_gain(0.5) < 0.6);
        assert!(parsed.in_gain(1.0) > 0.99);
    }
}
