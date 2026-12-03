use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use iced::widget::image;
use iced::{Color, Length};
use resvg::usvg;

macro_rules! encore_svg {
    ($size:expr, $paths:expr) => {
        concat!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 ",
            $size,
            " ",
            $size,
            "\" fill=\"#ffffff\">",
            $paths,
            "</svg>"
        )
        .as_bytes()
    };
}

// --- Spotify Encore SVG paths (%APPDATA%\Spotify\Apps\xpui) ---

#[allow(dead_code)]
pub const SPOTIFY_LOGO: &[u8] = encore_svg!(
    "24",
    "<path d='M12.438 1.009C6.368.769 1.251 5.494 1.008 11.565c-.24 6.07 4.485 11.186 10.556 11.426 6.07.242 11.185-4.484 11.427-10.554S18.507 1.251 12.438 1.009m4.644 16.114a.657.657 0 0 1-.897.246 13.2 13.2 0 0 0-4.71-1.602 13.2 13.2 0 0 0-4.968.242.658.658 0 0 1-.31-1.278 14.5 14.5 0 0 1 5.46-.265c1.837.257 3.579.851 5.177 1.76.315.178.425.58.246.896zm1.445-2.887a.853.853 0 0 1-1.158.344 16.2 16.2 0 0 0-5.475-1.797 16.2 16.2 0 0 0-5.758.219.855.855 0 0 1-1.018-.65.85.85 0 0 1 .65-1.018 17.9 17.9 0 0 1 6.362-.241 17.9 17.9 0 0 1 6.049 1.985c.415.224.57.743.344 1.158zm1.602-3.255a1.05 1.05 0 0 1-1.418.448 19.7 19.7 0 0 0-6.341-2.025 19.6 19.6 0 0 0-6.655.199 1.05 1.05 0 1 1-.417-2.06 21.7 21.7 0 0 1 7.364-.22 21.7 21.7 0 0 1 7.019 2.24c.515.268.715.903.448 1.418'/>"
);

pub const HOME_OUTLINE: &[u8] = encore_svg!(
    "24",
    "<path d='M12.5 3.247a1 1 0 0 0-1 0L4 7.577V20h4.5v-6a1 1 0 0 1 1-1h5a1 1 0 0 1 1 1v6H20V7.577zm-2-1.732a3 3 0 0 1 3 0l7.5 4.33a2 2 0 0 1 1 1.732V21a1 1 0 0 1-1 1h-6.5a1 1 0 0 1-1-1v-6h-3v6a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V7.577a2 2 0 0 1 1-1.732z'/>"
);

pub const HOME_FILLED: &[u8] = encore_svg!(
    "24",
    "<path d='M13.5 1.515a3 3 0 0 0-3 0L3 5.845a2 2 0 0 0-1 1.732V21a1 1 0 0 0 1 1h6a1 1 0 0 0 1-1v-6h4v6a1 1 0 0 0 1 1h6a1 1 0 0 0 1-1V7.577a2 2 0 0 0-1-1.732z'/>"
);

pub const SEARCH_24: &[u8] = encore_svg!(
    "24",
    "<path d='M10.533 1.27893C5.35215 1.27893 1.12598 5.41887 1.12598 10.5579C1.12598 15.697 5.35215 19.8369 10.533 19.8369C12.767 19.8369 14.8235 19.0671 16.4402 17.7794L20.7929 22.132C21.1834 22.5226 21.8166 22.5226 22.2071 22.132C22.5976 21.7415 22.5976 21.1083 22.2071 20.7178L17.8634 16.3741C19.1616 14.7849 19.94 12.7634 19.94 10.5579C19.94 5.41887 15.7138 1.27893 10.533 1.27893ZM3.12598 10.5579C3.12598 6.55226 6.42768 3.27893 10.533 3.27893C14.6383 3.27893 17.94 6.55226 17.94 10.5579C17.94 14.5636 14.6383 17.8369 10.533 17.8369C6.42768 17.8369 3.12598 14.5636 3.12598 10.5579Z'/>"
);

pub const SEARCH_16: &[u8] = encore_svg!(
    "16",
    "<path d='M7 1.75a5.25 5.25 0 1 0 0 10.5 5.25 5.25 0 0 0 0-10.5M.25 7a6.75 6.75 0 1 1 12.096 4.12l3.184 3.185a.75.75 0 1 1-1.06 1.06L11.304 12.2A6.75 6.75 0 0 1 .25 7'/>"
);

pub const BROWSE_OUTLINE: &[u8] = encore_svg!(
    "16",
    "<path d='M.404 6.278A.75.75 0 0 1 .987 6h14a.75.75 0 0 1 .733.906l-1.81 8.5a.75.75 0 0 1-.733.594H2.797a.75.75 0 0 1-.734-.594l-1.81-8.5a.75.75 0 0 1 .15-.628zM1.914 7.5l1.49 7h9.166l1.49-7z'/><path d='M9.987 11c0 .736-.896 1.333-2 1.333s-2-.597-2-1.333.895-1.333 2-1.333 2 .597 2 1.333M2 1.25A.75.75 0 0 1 2.75.5h10.5a.75.75 0 0 1 .75.75V4h-1.5V2h-9v2H2z'/>"
);

pub const BROWSE_FILLED: &[u8] = encore_svg!(
    "16",
    "<path d='M2 1.2a.7.7 0 0 1 .7-.7h10.6a.7.7 0 0 1 .7.7V4H2zM.987 6a.75.75 0 0 0-.734.906l1.81 8.5a.75.75 0 0 0 .733.594h10.38a.75.75 0 0 0 .734-.594l1.81-8.5A.75.75 0 0 0 14.987 6zM8 13c-1.657 0-3-.895-3-2s1.343-2 3-2 3 .895 3 2-1.343 2-3 2'/>"
);

pub const LIBRARY_24: &[u8] = encore_svg!(
    "24",
    "<path d='M3 22a1 1 0 0 1-1-1V3a1 1 0 0 1 2 0v18a1 1 0 0 1-1 1M15.5 2.134A1 1 0 0 0 14 3v18a1 1 0 0 0 1 1h6a1 1 0 0 0 1-1V6.464a1 1 0 0 0-.5-.866zM9 2a1 1 0 0 0-1 1v18a1 1 0 1 0 2 0V3a1 1 0 0 0-1-1'/>"
);

pub const CHEVRON_LEFT: &[u8] = encore_svg!(
    "16",
    "<path d='M11.03.47a.75.75 0 0 1 0 1.06L4.56 8l6.47 6.47a.75.75 0 1 1-1.06 1.06L2.44 8 9.97.47a.75.75 0 0 1 1.06 0'/>"
);

pub const CHEVRON_RIGHT: &[u8] = encore_svg!(
    "16",
    "<path d='M4.97.47a.75.75 0 0 0 0 1.06L11.44 8l-6.47 6.47a.75.75 0 1 0 1.06 1.06L13.56 8 6.03.47a.75.75 0 0 0-1.06 0'/>"
);

pub const PLAY_16: &[u8] = encore_svg!(
    "16",
    "<path d='M3 1.713a.7.7 0 0 1 1.05-.607l10.89 6.288a.7.7 0 0 1 0 1.212L4.05 14.894A.7.7 0 0 1 3 14.288z'/>"
);

pub const PLAY_24: &[u8] = encore_svg!(
    "24",
    "<path d='m7.05 3.606 13.49 7.788a.7.7 0 0 1 0 1.212L7.05 20.394A.7.7 0 0 1 6 19.788V4.212a.7.7 0 0 1 1.05-.606'/>"
);

pub const PAUSE_16: &[u8] = encore_svg!(
    "16",
    "<path d='M2.7 1a.7.7 0 0 0-.7.7v12.6a.7.7 0 0 0 .7.7h2.6a.7.7 0 0 0 .7-.7V1.7a.7.7 0 0 0-.7-.7zm8 0a.7.7 0 0 0-.7.7v12.6a.7.7 0 0 0 .7.7h2.6a.7.7 0 0 0 .7-.7V1.7a.7.7 0 0 0-.7-.7z'/>"
);

pub const PAUSE_24: &[u8] = encore_svg!(
    "24",
    "<path d='M5.7 3a.7.7 0 0 0-.7.7v16.6a.7.7 0 0 0 .7.7h2.6a.7.7 0 0 0 .7-.7V3.7a.7.7 0 0 0-.7-.7zm10 0a.7.7 0 0 0-.7.7v16.6a.7.7 0 0 0 .7.7h2.6a.7.7 0 0 0 .7-.7V3.7a.7.7 0 0 0-.7-.7z'/>"
);

pub const PREV_16: &[u8] = encore_svg!(
    "16",
    "<path d='M3.3 1a.7.7 0 0 1 .7.7v5.15l9.95-5.744a.7.7 0 0 1 1.05.606v12.575a.7.7 0 0 1-1.05.607L4 9.149V14.3a.7.7 0 0 1-.7.7H1.7a.7.7 0 0 1-.7-.7V1.7a.7.7 0 0 1 .7-.7z'/>"
);

pub const NEXT_16: &[u8] = encore_svg!(
    "16",
    "<path d='M12.7 1a.7.7 0 0 0-.7.7v5.15L2.05 1.107A.7.7 0 0 0 1 1.712v12.575a.7.7 0 0 0 1.05.607L12 9.149V14.3a.7.7 0 0 0 .7.7h1.6a.7.7 0 0 0 .7-.7V1.7a.7.7 0 0 0-.7-.7z'/>"
);

pub const SHUFFLE_16: &[u8] = encore_svg!(
    "16",
    "<path d='M13.151.922a.75.75 0 1 0-1.06 1.06L13.109 3H11.16a3.75 3.75 0 0 0-2.873 1.34l-6.173 7.356A2.25 2.25 0 0 1 .39 12.5H0V14h.391a3.75 3.75 0 0 0 2.873-1.34l6.173-7.356a2.25 2.25 0 0 1 1.724-.804h1.947l-1.017 1.018a.75.75 0 0 0 1.06 1.06L15.98 3.75zM.391 3.5H0V2h.391c1.109 0 2.16.49 2.873 1.34L4.89 5.277l-.979 1.167-1.796-2.14A2.25 2.25 0 0 0 .39 3.5z'/><path d='m7.5 10.723.98-1.167.957 1.14a2.25 2.25 0 0 0 1.724.804h1.947l-1.017-1.018a.75.75 0 1 1 1.06-1.06l2.829 2.828-2.829 2.828a.75.75 0 1 1-1.06-1.06L13.109 13H11.16a3.75 3.75 0 0 1-2.873-1.34l-.787-.938z'/>"
);

pub const REPEAT_16: &[u8] = encore_svg!(
    "16",
    "<path d='M0 4.75A3.75 3.75 0 0 1 3.75 1h8.5A3.75 3.75 0 0 1 16 4.75v5a3.75 3.75 0 0 1-3.75 3.75H9.81l1.018 1.018a.75.75 0 1 1-1.06 1.06L6.939 12.75l2.829-2.828a.75.75 0 1 1 1.06 1.06L9.811 12h2.439a2.25 2.25 0 0 0 2.25-2.25v-5a2.25 2.25 0 0 0-2.25-2.25h-8.5A2.25 2.25 0 0 0 1.5 4.75v5A2.25 2.25 0 0 0 3.75 12H5v1.5H3.75A3.75 3.75 0 0 1 0 9.75z'/>"
);

pub const REPEAT_ONE_16: &[u8] = encore_svg!(
    "16",
    "<path d='M0 4.75A3.75 3.75 0 0 1 3.75 1h.75v1.5h-.75A2.25 2.25 0 0 0 1.5 4.75v5A2.25 2.25 0 0 0 3.75 12H5v1.5H3.75A3.75 3.75 0 0 1 0 9.75zM12.25 2.5a2.25 2.25 0 0 1 2.25 2.25v5A2.25 2.25 0 0 1 12.25 12H9.81l1.018-1.018a.75.75 0 0 0-1.06-1.06L6.939 12.75l2.829 2.828a.75.75 0 1 0 1.06-1.06L9.811 13.5h2.439A3.75 3.75 0 0 0 16 9.75v-5A3.75 3.75 0 0 0 12.25 1h-.75v1.5z'/><path d='m8 1.85.77.694H6.095V1.488q1.046-.077 1.507-.385.474-.308.583-.913h1.32V8H8z'/><path d='M8.77 2.544 8 1.85v.693z'/>"
);

pub const HEART_FILLED_16: &[u8] = encore_svg!(
    "16",
    "<path d='M15.724 4.22A4.31 4.31 0 0 0 12.192.814a4.27 4.27 0 0 0-3.622 1.13.837.837 0 0 1-1.14 0 4.272 4.272 0 0 0-6.21 5.855l5.916 7.05a1.128 1.128 0 0 0 1.727 0l5.916-7.05a4.23 4.23 0 0 0 .945-3.577z'/>"
);

pub const CHECK_CIRCLE_16: &[u8] = encore_svg!(
    "16",
    "<path d='M0 8a8 8 0 1 1 16 0A8 8 0 0 1 0 8m11.748-1.97a.75.75 0 0 0-1.06-1.06l-4.47 4.47-1.405-1.406a.75.75 0 1 0-1.061 1.06l2.466 2.467 5.53-5.53z'/>"
);

pub const PLUS_CIRCLE_16: &[u8] = encore_svg!(
    "16",
    "<path d='M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13M0 8a8 8 0 1 1 16 0A8 8 0 0 1 0 8'/><path d='M11.75 8a.75.75 0 0 1-.75.75H8.75V11a.75.75 0 0 1-1.5 0V8.75H5a.75.75 0 0 1 0-1.5h2.25V5a.75.75 0 0 1 1.5 0v2.25H11a.75.75 0 0 1 .75.75'/>"
);

pub const PLUS_16: &[u8] = encore_svg!(
    "16",
    "<path d='M15.25 8a.75.75 0 0 1-.75.75H8.75v5.75a.75.75 0 0 1-1.5 0V8.75H1.5a.75.75 0 0 1 0-1.5h5.75V1.5a.75.75 0 0 1 1.5 0v5.75h5.75a.75.75 0 0 1 .75.75'/>"
);

pub const QUEUE_16: &[u8] = encore_svg!(
    "16",
    "<path d='M15 14.5H5V13h10zm0-5.75H5v-1.5h10zM15 3H5V1.5h10zM3 3H1V1.5h2zm0 11.5H1V13h2zm0-5.75H1v-1.5h2z'/>"
);

pub const NOW_PLAYING_VIEW_16: &[u8] = encore_svg!(
    "16",
    "<path d='M11.196 8 6 5v6z'/><path d='M15.002 1.75A1.75 1.75 0 0 0 13.252 0h-10.5a1.75 1.75 0 0 0-1.75 1.75v12.5c0 .966.783 1.75 1.75 1.75h10.5a1.75 1.75 0 0 0 1.75-1.75zm-1.75-.25a.25.25 0 0 1 .25.25v12.5a.25.25 0 0 1-.25.25h-10.5a.25.25 0 0 1-.25-.25V1.75a.25.25 0 0 1 .25-.25z'/>"
);

pub const LYRICS_16: &[u8] = encore_svg!(
    "16",
    "<path d='M13.426 2.574a2.831 2.831 0 0 0-4.797 1.55l3.247 3.247a2.831 2.831 0 0 0 1.55-4.797M10.5 8.118l-2.619-2.62L4.74 9.075 2.065 12.12a1.287 1.287 0 0 0 1.816 1.816l3.06-2.688 3.56-3.129zM7.12 4.094a4.331 4.331 0 1 1 4.786 4.786l-3.974 3.493-3.06 2.689a2.787 2.787 0 0 1-3.933-3.933l2.676-3.045z'/>"
);

pub const DEVICES_16: &[u8] = encore_svg!(
    "16",
    "<path d='M6 2.75C6 1.784 6.784 1 7.75 1h6.5c.966 0 1.75.784 1.75 1.75v10.5A1.75 1.75 0 0 1 14.25 15h-6.5A1.75 1.75 0 0 1 6 13.25zm1.75-.25a.25.25 0 0 0-.25.25v10.5c0 .138.112.25.25.25h6.5a.25.25 0 0 0 .25-.25V2.75a.25.25 0 0 0-.25-.25zm-6 0a.25.25 0 0 0-.25.25v6.5c0 .138.112.25.25.25H4V11H1.75A1.75 1.75 0 0 1 0 9.25v-6.5C0 1.784.784 1 1.75 1H4v1.5zM4 15H2v-1.5h2z'/><path d='M13 10a2 2 0 1 1-4 0 2 2 0 0 1 4 0m-1-5a1 1 0 1 1-2 0 1 1 0 0 1 2 0'/>"
);

pub const VOLUME_MUTE_16: &[u8] = encore_svg!(
    "16",
    "<path d='M13.86 5.47a.75.75 0 0 0-1.061 0l-1.47 1.47-1.47-1.47A.75.75 0 0 0 8.8 6.53L10.269 8l-1.47 1.47a.75.75 0 1 0 1.06 1.06l1.47-1.47 1.47 1.47a.75.75 0 0 0 1.06-1.06L12.39 8l1.47-1.47a.75.75 0 0 0 0-1.06'/><path d='M10.116 1.5A.75.75 0 0 0 8.991.85l-6.925 4a3.64 3.64 0 0 0-1.33 4.967 3.64 3.64 0 0 0 1.33 1.332l6.925 4a.75.75 0 0 0 1.125-.649v-1.906a4.7 4.7 0 0 1-1.5-.694v1.3L2.817 9.852a2.14 2.14 0 0 1-.781-2.92c.187-.324.456-.594.78-.782l5.8-3.35v1.3c.45-.313.956-.55 1.5-.694z'/>"
);

pub const VOLUME_LOW_16: &[u8] = encore_svg!(
    "16",
    "<path d='M9.741.85a.75.75 0 0 1 .375.65v13a.75.75 0 0 1-1.125.65l-6.925-4a3.64 3.64 0 0 1-1.33-4.967 3.64 3.64 0 0 1 1.33-1.332l6.925-4a.75.75 0 0 1 .75 0zm-6.924 5.3a2.14 2.14 0 0 0 0 3.7l5.8 3.35V2.8zm8.683 4.29V5.56a2.75 2.75 0 0 1 0 4.88'/>"
);

pub const VOLUME_MED_16: &[u8] = encore_svg!(
    "16",
    "<path d='M9.741.85a.75.75 0 0 1 .375.65v13a.75.75 0 0 1-1.125.65l-6.925-4a3.64 3.64 0 0 1-1.33-4.967 3.64 3.64 0 0 1 1.33-1.332l6.925-4a.75.75 0 0 1 .75 0zm-6.924 5.3a2.14 2.14 0 0 0 0 3.7l5.8 3.35V2.8zm8.683 6.087a4.502 4.502 0 0 0 0-8.474v1.65a3 3 0 0 1 0 5.175z'/>"
);

pub const VOLUME_HIGH_16: &[u8] = encore_svg!(
    "16",
    "<path d='M9.741.85a.75.75 0 0 1 .375.65v13a.75.75 0 0 1-1.125.65l-6.925-4a3.64 3.64 0 0 1-1.33-4.967 3.64 3.64 0 0 1 1.33-1.332l6.925-4a.75.75 0 0 1 .75 0zm-6.924 5.3a2.14 2.14 0 0 0 0 3.7l5.8 3.35V2.8zm8.683 4.29V5.56a2.75 2.75 0 0 1 0 4.88'/><path d='M11.5 13.614a5.752 5.752 0 0 0 0-11.228v1.55a4.252 4.252 0 0 1 0 8.127z'/>"
);

pub const CLOCK_16: &[u8] = encore_svg!(
    "16",
    "<path d='M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13M0 8a8 8 0 1 1 16 0A8 8 0 0 1 0 8'/><path d='M8 3.25a.75.75 0 0 1 .75.75v3.25H11a.75.75 0 0 1 0 1.5H7.25V4A.75.75 0 0 1 8 3.25'/>"
);

pub const MORE_DOTS_16: &[u8] = encore_svg!(
    "16",
    "<path d='M3 8a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0m6.5 0a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0M16 8a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0'/>"
);

pub const BELL_16: &[u8] = encore_svg!(
    "16",
    "<path d='M8 1.5a4 4 0 0 0-4 4v3.27a.75.75 0 0 1-.1.373L2.255 12h11.49L12.1 9.142a.75.75 0 0 1-.1-.374V5.5a4 4 0 0 0-4-4m-5.5 4a5.5 5.5 0 0 1 11 0v3.067l2.193 3.809a.75.75 0 0 1-.65 1.124H10.5a2.5 2.5 0 0 1-5 0H.957a.75.75 0 0 1-.65-1.124L2.5 8.569zm4.5 8a1 1 0 1 0 2 0z'/>"
);

pub const MUSIC_NOTE_16: &[u8] = encore_svg!(
    "16",
    "<path d='M10 2v9.5a2.75 2.75 0 1 1-2.75-2.75H8.5V2zm-1.5 8.25H7.25A1.25 1.25 0 1 0 8.5 11.5z'/>"
);

#[allow(dead_code)]
pub const EQUALISER_14: &[u8] = b"<svg width=\"14\" height=\"14\" viewBox=\"0 0 14 14\" fill=\"#1ed760\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M4 14H6V0H4V14ZM0 14H2V4H0V14ZM12 7V14H14V7H12ZM8 14H10V10H8V14Z\"/></svg>";

pub const CLOSE_16: &[u8] = encore_svg!(
    "16",
    "<path d='M2.47 2.47a.75.75 0 0 1 1.06 0L8 6.94l4.47-4.47a.75.75 0 1 1 1.06 1.06L9.06 8l4.47 4.47a.75.75 0 1 1-1.06 1.06L8 9.06l-4.47 4.47a.75.75 0 0 1-1.06-1.06L6.94 8 2.47 3.53a.75.75 0 0 1 0-1.06'/>"
);

pub const VIDEO_16: &[u8] = encore_svg!(
    "16",
    "<path d='M1.75 2.5A1.75 1.75 0 0 0 0 4.25v7.5C0 12.716.784 13.5 1.75 13.5h8.5A1.75 1.75 0 0 0 12 11.75V9.68l2.82 1.88A.75.75 0 0 0 16 10.94V5.06a.75.75 0 0 0-1.18-.62L12 6.32V4.25a1.75 1.75 0 0 0-1.75-1.75zm0 1.5h8.5a.25.25 0 0 1 .25.25v7.5a.25.25 0 0 1-.25.25h-8.5a.25.25 0 0 1-.25-.25v-7.5a.25.25 0 0 1 .25-.25M12 8l2.5-1.67v3.34z'/>"
);

pub const SYNC_16: &[u8] = encore_svg!(
    "16",
    "<path d='M8 2.5a5.5 5.5 0 0 0-4.96 3.12.75.75 0 1 1-1.35-.65A7 7 0 0 1 13.5 4.02V2.25a.75.75 0 0 1 1.5 0v3.7a.75.75 0 0 1-.75.75h-3.7a.75.75 0 0 1 0-1.5h2.01A5.5 5.5 0 0 0 8 2.5m5.65 7.93a.75.75 0 0 1 .65.95A7 7 0 0 1 2.5 11.98v1.77a.75.75 0 0 1-1.5 0v-3.7a.75.75 0 0 1 .75-.75h3.7a.75.75 0 0 1 0 1.5H3.44A5.5 5.5 0 0 0 12.96 10.4a.75.75 0 0 1 .69.03'/>"
);

pub const MIX_16: &[u8] = encore_svg!(
    "16",
    "<path d='M3.75 1a.75.75 0 0 1 .75.75v3.5h1.25a.75.75 0 0 1 0 1.5H4.5v7.5a.75.75 0 0 1-1.5 0v-7.5H1.75a.75.75 0 0 1 0-1.5H3v-3.5A.75.75 0 0 1 3.75 1M8 1a.75.75 0 0 1 .75.75v7.5H10a.75.75 0 0 1 0 1.5H8.75v3.5a.75.75 0 0 1-1.5 0v-3.5H6a.75.75 0 0 1 0-1.5h1.25v-7.5A.75.75 0 0 1 8 1m4.25 0a.75.75 0 0 1 .75.75v2.5h1.25a.75.75 0 0 1 0 1.5H13v8.5a.75.75 0 0 1-1.5 0v-8.5h-1.25a.75.75 0 0 1 0-1.5h1.25v-2.5A.75.75 0 0 1 12.25 1'/>"
);

pub const WIN_MINIMIZE: &[u8] = encore_svg!(
    "16",
    "<path d='M3 8a.6.6 0 0 1 .6-.6h8.8a.6.6 0 0 1 0 1.2H3.6A.6.6 0 0 1 3 8'/>"
);

pub const WIN_MAXIMIZE: &[u8] = encore_svg!(
    "16",
    "<path d='M3.8 3h8.4a.8.8 0 0 1 .8.8v8.4a.8.8 0 0 1-.8.8H3.8a.8.8 0 0 1-.8-.8V3.8a.8.8 0 0 1 .8-.8m.4 1.2v7.6h7.6V4.2z'/>"
);

pub const WIN_RESTORE: &[u8] = encore_svg!(
    "16",
    "<path d='M5.5 2.5h7a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1H11v-1.2h1.3v-6.6H5.7V5H4.5V3.5a1 1 0 0 1 1-1'/><path d='M3.5 5.5h6.5a1 1 0 0 1 1 1V13a1 1 0 0 1-1 1H3.5a1 1 0 0 1-1-1V6.5a1 1 0 0 1 1-1m.2 1.2v6.1h6.1V6.7z'/>"
);

pub const WIN_CLOSE: &[u8] = encore_svg!(
    "16",
    "<path d='M3.22 3.22a.55.55 0 0 1 .78 0L8 7.22l4-4a.55.55 0 1 1 .78.78L8.78 8l4 4a.55.55 0 1 1-.78.78L8 8.78l-4 4a.55.55 0 1 1-.78-.78L7.22 8l-4-4a.55.55 0 0 1 0-.78'/>"
);

static ICON_CACHE: OnceLock<Mutex<HashMap<(usize, u32, [u8; 4]), image::Handle>>> = OnceLock::new();

fn gaussian_blur_alpha(src: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let mut k = [0.0_f32; 5];
    let mut sum = 0.0_f32;
    let denom = 2.0 * sigma * sigma;
    for (idx, d) in (-2_i32..=2_i32).enumerate() {
        let v = (-(d * d) as f32 / denom).exp();
        k[idx] = v;
        sum += v;
    }
    for v in &mut k {
        *v /= sum;
    }

    let mut horiz = vec![0.0_f32; w * h];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let mut acc = 0.0_f32;
            for (ki, dx) in (-2_isize..=2_isize).enumerate() {
                let nx = x as isize + dx;
                if nx >= 0 && nx < w as isize {
                    acc += src[row + nx as usize] * k[ki];
                }
            }
            horiz[row + x] = acc;
        }
    }

    let mut out = vec![0.0_f32; w * h];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let mut acc = 0.0_f32;
            for (ki, dy) in (-2_isize..=2_isize).enumerate() {
                let ny = y as isize + dy;
                if ny >= 0 && ny < h as isize {
                    acc += horiz[ny as usize * w + x] * k[ki];
                }
            }
            out[row + x] = acc;
        }
    }
    out
}

fn rasterize_smooth_icon_rgba(bytes: &[u8], size: f32, rgba: [u8; 4]) -> (u32, u32, Vec<u8>) {
    let scale = 3.0_f32;
    let inset = 1.5_f32;
    let dim = ((size.max(8.0) * scale).ceil() as u32).max(18);
    let len = (dim * dim) as usize;
    let mut alpha_mask = vec![0.0_f32; len];

    if let Ok(tree) = usvg::Tree::from_data(bytes, &usvg::Options::default()) {
        if let Some(mut pixmap) = tiny_skia::Pixmap::new(dim, dim) {
            let tsize = tree.size();
            let avail = (dim as f32 - inset * 2.0).max(4.0);
            let s = (avail / tsize.width().max(1.0)).min(avail / tsize.height().max(1.0));
            let tx = (dim as f32 - tsize.width() * s) * 0.5;
            let ty = (dim as f32 - tsize.height() * s) * 0.5;
            let transform = tiny_skia::Transform::from_scale(s, s).post_translate(tx, ty);
            resvg::render(&tree, transform, &mut pixmap.as_mut());

            for (i, px) in pixmap.data().chunks_exact(4).enumerate() {
                alpha_mask[i] = px[3] as f32 / 255.0;
            }
        }
    }

    // Subtle subpixel soften so small vector strokes don't look harsh or jagged.
    let sigma = if size <= 18.0 { 1.15 } else { 0.85 };
    let blurred = gaussian_blur_alpha(&alpha_mask, dim as usize, dim as usize, sigma);
    let opacity = rgba[3] as f32 / 255.0;

    let mut out = Vec::with_capacity(len * 4);
    for a in blurred {
        let a_u8 = (a * opacity * 255.0).round().clamp(0.0, 255.0) as u8;
        out.extend_from_slice(&[rgba[0], rgba[1], rgba[2], a_u8]);
    }
    (dim, dim, out)
}

pub fn icon<'a>(bytes: &'static [u8], size: f32, color: Color) -> image::Image<image::Handle> {
    let rgba = color.into_rgba8();
    let size_key = (size.max(8.0) * 10.0).round() as u32;
    let key = (bytes.as_ptr() as usize, size_key, rgba);

    let cache = ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let handle = {
        let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(h) = guard.get(&key) {
            h.clone()
        } else {
            let (w, h, pixels) = rasterize_smooth_icon_rgba(bytes, size, rgba);
            let created = image::Handle::from_rgba(w, h, pixels);
            guard.insert(key, created.clone());
            created
        }
    };

    image::Image::new(handle)
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .filter_method(image::FilterMethod::Linear)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_rasterizes_with_smooth_alpha() {
        let (w, h, rgba) = rasterize_smooth_icon_rgba(PLAY_16, 16.0, [255, 255, 255, 255]);
        assert!(w >= 48 && h >= 48);
        assert_eq!(rgba.len(), (w * h * 4) as usize);
        let has_mid_alpha = rgba
            .chunks_exact(4)
            .any(|px| px[3] > 10 && px[3] < 245 && px[0] == 255 && px[1] == 255 && px[2] == 255);
        assert!(has_mid_alpha, "expected anti-aliased edge alpha");
    }
}
