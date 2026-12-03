use iced::font::{Family, Weight};
use iced::widget::{scrollable, slider};
use iced::{Background, Border, Color, Font, Theme};

// Authentic Spotify Mix UI fonts (%APPDATA%\Spotify\Apps\xpui\fonts)
pub const APP_LOGO_PNG: &[u8] = include_bytes!("../assets/logo.png");
pub const APP_LOGO_TOPBAR_PNG: &[u8] = include_bytes!("../assets/logo_topbar.png");
pub const LOGIN_QR_PNG: &[u8] = include_bytes!("../assets/login_qr.png");

pub fn load_window_icon() -> Option<iced::window::Icon> {
    let img = image::load_from_memory(APP_LOGO_PNG).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    iced::window::icon::from_rgba(img.into_raw(), w, h).ok()
}

pub const FONT_UI_REGULAR_BYTES: &[u8] = include_bytes!("../assets/fonts/SpotifyMixUI-Regular.ttf");
pub const FONT_UI_BOLD_BYTES: &[u8] = include_bytes!("../assets/fonts/SpotifyMixUI-Bold.ttf");
pub const FONT_TITLE_BOLD_BYTES: &[u8] = include_bytes!("../assets/fonts/SpotifyMixUITitle-Bold.ttf");
pub const FONT_TITLE_EXTRABOLD_BYTES: &[u8] =
    include_bytes!("../assets/fonts/SpotifyMixUITitle-Extrabold.ttf");

pub const FONT_UI: Font = Font {
    family: Family::Name("Spotify Mix UI"),
    weight: Weight::Normal,
    ..Font::DEFAULT
};

pub const FONT_UI_BOLD: Font = Font {
    family: Family::Name("Spotify Mix UI"),
    weight: Weight::Bold,
    ..Font::DEFAULT
};

pub const FONT_TITLE_BOLD: Font = Font {
    family: Family::Name("Spotify Mix UI Title"),
    weight: Weight::Bold,
    ..Font::DEFAULT
};

pub const FONT_TITLE_EXTRABOLD: Font = Font {
    family: Family::Name("Spotify Mix UI Title Extrabold"),
    weight: Weight::Normal,
    ..Font::DEFAULT
};

/// UI color tokens extracted from Spotify Encore theme (%APPDATA%\Spotify\Apps\xpui\colors.css)
pub struct SpotifyPalette;

impl SpotifyPalette {
    /// --spice-sidebar: #000000
    pub const SIDEBAR: Color = Color::from_rgb(0.0, 0.0, 0.0);
    /// --spice-main: #121212
    pub const MAIN: Color = Color::from_rgb(18.0 / 255.0, 18.0 / 255.0, 18.0 / 255.0);
    /// --spice-highlight: #1a1a1a
    pub const HIGHLIGHT: Color = Color::from_rgb(26.0 / 255.0, 26.0 / 255.0, 26.0 / 255.0);
    /// Search / Global nav pill background (#1f1f1f)
    pub const NAV_PILL: Color = Color::from_rgb(31.0 / 255.0, 31.0 / 255.0, 31.0 / 255.0);
    /// --spice-main-elevated: #242424
    pub const MAIN_ELEVATED: Color = Color::from_rgb(36.0 / 255.0, 36.0 / 255.0, 36.0 / 255.0);
    /// --spice-card: #282828
    pub const CARD: Color = Color::from_rgb(40.0 / 255.0, 40.0 / 255.0, 40.0 / 255.0);
    /// --spice-highlight-elevated: #2a2a2a
    pub const HIGHLIGHT_ELEVATED: Color = Color::from_rgb(42.0 / 255.0, 42.0 / 255.0, 42.0 / 255.0);
    /// Slider rail (#4d4d4d)
    pub const SLIDER_RAIL: Color = Color::from_rgb(77.0 / 255.0, 77.0 / 255.0, 77.0 / 255.0);
    /// --spice-button-disabled: #535353
    pub const BUTTON_DISABLED: Color = Color::from_rgb(83.0 / 255.0, 83.0 / 255.0, 83.0 / 255.0);

    /// --spice-text: #ffffff
    pub const TEXT: Color = Color::WHITE;
    /// --spice-subtext: #b3b3b3
    pub const SUBTEXT: Color = Color::from_rgb(179.0 / 255.0, 179.0 / 255.0, 179.0 / 255.0);

    /// --spice-button: #1db954
    pub const BUTTON: Color = Color::from_rgb(29.0 / 255.0, 185.0 / 255.0, 84.0 / 255.0);
    /// --spice-button-active: #1ed760
    pub const BUTTON_ACTIVE: Color = Color::from_rgb(30.0 / 255.0, 215.0 / 255.0, 96.0 / 255.0);

    /// Translucent white tints used in Spotify Encore UI
    pub const TINT_SUBTLE: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.07);
    pub const TINT_HOVER: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.12);
    pub const TINT_ACTIVE: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.18);

    /// Liked Songs gradient colors
    pub const LIKED_TOP_LEFT: Color = Color::from_rgb(69.0 / 255.0, 10.0 / 255.0, 245.0 / 255.0);
    pub const LIKED_BOTTOM_RIGHT: Color = Color::from_rgb(196.0 / 255.0, 239.0 / 255.0, 217.0 / 255.0);
    pub const HOME_HEADER_ACCENT: Color = Color::from_rgb(32.0 / 255.0, 58.0 / 255.0, 67.0 / 255.0);
}

/// Exact layout tokens from xpui-snapshot.css
pub struct Layout;

impl Layout {
    pub const SIDEBAR_WIDTH: f32 = 280.0;
    pub const SIDEBAR_COLLAPSED_WIDTH: f32 = 72.0;
    pub const RIGHT_PANEL_WIDTH: f32 = 296.0;
    pub const PLAYER_BAR_HEIGHT: f32 = 80.0;
    pub const TOP_BAR_HEIGHT: f32 = 64.0;
    pub const PANEL_GAP: f32 = 8.0;
    pub const PANEL_RADIUS: f32 = 8.0;
}

/// Spotify-accurate thin progress/volume slider (white rail -> green on hover, circular thumb on hover/drag)
pub fn spotify_slider_style(_theme: &Theme, status: slider::Status) -> slider::Style {
    let active = matches!(status, slider::Status::Hovered | slider::Status::Dragged);
    let fill_color = if active {
        SpotifyPalette::BUTTON_ACTIVE
    } else {
        SpotifyPalette::TEXT
    };

    slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(fill_color),
                Background::Color(SpotifyPalette::SLIDER_RAIL),
            ),
            width: 4.0,
            border: Border {
                radius: 2.0.into(),
                ..Default::default()
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle {
                radius: if active { 6.0 } else { 0.0 },
            },
            background: Background::Color(SpotifyPalette::TEXT),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
    }
}

/// Spotify-accurate sleek dark overlay scrollbar
pub fn spotify_scrollbar_style(_theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let scroller_color = match status {
        scrollable::Status::Active => Color::from_rgba(1.0, 1.0, 1.0, 0.22),
        scrollable::Status::Hovered { .. } => Color::from_rgba(1.0, 1.0, 1.0, 0.42),
        scrollable::Status::Dragged { .. } => Color::from_rgba(1.0, 1.0, 1.0, 0.60),
    };

    let rail = scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller {
            color: scroller_color,
            border: Border {
                radius: 0.0.into(),
                ..Default::default()
            },
        },
    };

    scrollable::Style {
        container: iced::widget::container::Style::default(),
        vertical_rail: rail,
        horizontal_rail: rail,
        gap: None,
    }
}
