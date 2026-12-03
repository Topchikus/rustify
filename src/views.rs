use std::f32::consts::PI;

use iced::gradient::Linear;
use iced::widget::canvas::{self, Canvas, Frame, Path, Stroke};
use iced::widget::{
    button, column, container, horizontal_rule, image, mouse_area, rich_text, row, scrollable,
    slider, span, stack, text, text_input, vertical_rule, Space,
};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length, Point, Radians, Size};

use crate::discord_rpc::DiscordRpcStatus;
use crate::icons;
use crate::model::{
    browse_categories, format_duration, format_total_duration, harmonic_compatibility, HomeFilter,
    LibraryFilter, LyricLine, LyricsData, MixPreset, Playlist, RightPanel, Route, Track,
};
use crate::theme::{
    spotify_scrollbar_style, spotify_slider_style, Layout, SpotifyPalette, APP_LOGO_TOPBAR_PNG,
    FONT_TITLE_BOLD, FONT_TITLE_EXTRABOLD, FONT_UI, FONT_UI_BOLD, LOGIN_QR_PNG,
};
use crate::{App, Message, PasteField, TrackSource};

fn truncate(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn format_followers(n: u64, is_en: bool) -> String {
    if is_en {
        if n >= 1_000_000 {
            format!("{:.1}M followers", n as f64 / 1_000_000.0)
        } else if n >= 1_000 {
            format!("{:.1}K followers", n as f64 / 1_000.0)
        } else if n > 0 {
            format!("{n} followers")
        } else {
            String::new()
        }
    } else if n >= 1_000_000 {
        format!("{:.1} млн подписчиков", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1} тыс. подписчиков", n as f64 / 1_000.0)
    } else if n > 0 {
        format!("{n} подписчиков")
    } else {
        String::new()
    }
}

fn paste_pill_btn<'a>(field: PasteField, label: &'a str) -> Element<'a, Message> {
    button(
        text(label)
            .size(11)
            .font(FONT_UI_BOLD)
            .color(SpotifyPalette::TEXT),
    )
    .padding([4, 10])
    .style(|_, status| button::Style {
        background: Some(Background::Color(
            if matches!(status, button::Status::Hovered) {
                SpotifyPalette::HIGHLIGHT_ELEVATED
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, 0.09)
            },
        )),
        border: Border {
            radius: 8.0.into(),
            ..Default::default()
        },
        ..Default::default()
    })
    .on_press(Message::PasteTo(field))
    .into()
}

fn with_paste<'a, M: Clone + 'a>(
    input: iced::widget::TextInput<'a, M>,
    current_value: &str,
    on_set: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    Element::new(PasteWrapper {
        child: Element::from(input),
        current_value: current_value.to_string(),
        on_set: Box::new(on_set),
    })
}

#[derive(Default)]
struct PasteWrapperState {
    active: bool,
}

struct PasteWrapper<'a, M> {
    child: Element<'a, M>,
    current_value: String,
    on_set: Box<dyn Fn(String) -> M + 'a>,
}

fn clean_clipboard_text(raw: Option<String>) -> String {
    raw.unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

fn remap_shortcut_key<'a>(
    key: &iced::keyboard::Key,
    physical: iced::keyboard::key::Physical,
) -> Option<&'static str> {
    use iced::keyboard::key::{Code, Physical};
    use iced::keyboard::Key;
    match physical {
        Physical::Code(Code::KeyV) => return Some("v"),
        Physical::Code(Code::KeyC) => return Some("c"),
        Physical::Code(Code::KeyX) => return Some("x"),
        Physical::Code(Code::KeyA) => return Some("a"),
        _ => {}
    }
    if let Key::Character(c) = key.as_ref() {
        return match c {
            "v" | "V" | "м" | "М" => Some("v"),
            "c" | "C" | "с" | "С" => Some("c"),
            "x" | "X" | "ч" | "Ч" => Some("x"),
            "a" | "A" | "ф" | "Ф" => Some("a"),
            _ => None,
        };
    }
    None
}

impl<'a, M: Clone> iced::advanced::Widget<M, iced::Theme, iced::Renderer> for PasteWrapper<'a, M> {
    fn tag(&self) -> iced::advanced::widget::tree::Tag {
        iced::advanced::widget::tree::Tag::of::<PasteWrapperState>()
    }

    fn state(&self) -> iced::advanced::widget::tree::State {
        iced::advanced::widget::tree::State::new(PasteWrapperState::default())
    }

    fn children(&self) -> Vec<iced::advanced::widget::tree::Tree> {
        vec![iced::advanced::widget::tree::Tree::new(&self.child)]
    }

    fn diff(&self, tree: &mut iced::advanced::widget::tree::Tree) {
        tree.diff_children(std::slice::from_ref(&self.child));
    }

    fn size(&self) -> Size<Length> {
        self.child.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.child.as_widget().size_hint()
    }

    fn layout(
        &self,
        tree: &mut iced::advanced::widget::tree::Tree,
        renderer: &iced::Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        self.child
            .as_widget()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        tree: &iced::advanced::widget::tree::Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &iced::advanced::renderer::Style,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
    ) {
        self.child.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn operate(
        &self,
        tree: &mut iced::advanced::widget::tree::Tree,
        layout: iced::advanced::Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        self.child
            .as_widget()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn mouse_interaction(
        &self,
        tree: &iced::advanced::widget::tree::Tree,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
        renderer: &iced::Renderer,
    ) -> iced::mouse::Interaction {
        self.child.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut iced::advanced::widget::tree::Tree,
        layout: iced::advanced::Layout<'_>,
        renderer: &iced::Renderer,
        translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, M, iced::Theme, iced::Renderer>> {
        self.child
            .as_widget_mut()
            .overlay(&mut tree.children[0], layout, renderer, translation)
    }

    fn on_event(
        &mut self,
        tree: &mut iced::advanced::widget::tree::Tree,
        event: iced::Event,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, M>,
        viewport: &iced::Rectangle,
    ) -> iced::event::Status {
        let st = tree.state.downcast_mut::<PasteWrapperState>();
        match &event {
            iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)) => {
                st.active = cursor.is_over(layout.bounds());
            }
            iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Right))
                if cursor.is_over(layout.bounds()) =>
            {
                st.active = true;
                let txt = clean_clipboard_text(
                    clipboard.read(iced::advanced::clipboard::Kind::Standard),
                );
                if !txt.is_empty() {
                    let next = if self.current_value.is_empty() {
                        txt
                    } else {
                        format!("{}{}", self.current_value, txt)
                    };
                    shell.publish((self.on_set)(next));
                }
                return iced::event::Status::Captured;
            }
            _ => {}
        }

        // Remap Ctrl + Russian layout / physical shortcut keys (V/C/X/A) to Latin before child text_input
        let forwarded = match &event {
            iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                key,
                physical_key,
                location,
                modifiers,
                ..
            }) if modifiers.command() && !modifiers.alt() => {
                if let Some(latin) = remap_shortcut_key(key, *physical_key) {
                    let mapped = iced::keyboard::Key::Character(latin.into());
                    iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                        key: mapped.clone(),
                        modified_key: mapped,
                        physical_key: *physical_key,
                        location: *location,
                        modifiers: *modifiers,
                        text: None,
                    })
                } else {
                    event.clone()
                }
            }
            _ => event.clone(),
        };

        let status = self.child.as_widget_mut().on_event(
            &mut tree.children[0],
            forwarded,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );

        if status == iced::event::Status::Ignored && st.active {
            if let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                key,
                physical_key,
                modifiers,
                ..
            }) = &event
            {
                let is_shift_insert = modifiers.shift()
                    && matches!(
                        key,
                        iced::keyboard::Key::Named(iced::keyboard::key::Named::Insert)
                    );
                let is_paste = is_shift_insert
                    || (modifiers.command()
                        && !modifiers.alt()
                        && remap_shortcut_key(key, *physical_key) == Some("v"));
                if is_paste {
                    let txt = clean_clipboard_text(
                        clipboard.read(iced::advanced::clipboard::Kind::Standard),
                    );
                    if !txt.is_empty() {
                        let next = if self.current_value.is_empty() {
                            txt
                        } else {
                            format!("{}{}", self.current_value, txt)
                        };
                        shell.publish((self.on_set)(next));
                    }
                    return iced::event::Status::Captured;
                }
            }
        }

        status
    }
}

struct CoverTiltCanvas {
    handle: iced::widget::image::Handle,
    accent: Color,
    open_ease: f32,
    ambient_t: f32,
}

#[derive(Default)]
struct CoverTiltState {
    target: Option<(f32, f32)>,
    smooth: std::cell::Cell<(f32, f32)>,
}

impl<Message> canvas::Program<Message> for CoverTiltCanvas {
    type State = CoverTiltState;

    fn update(
        &self,
        state: &mut Self::State,
        event: canvas::Event,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        if let canvas::Event::Mouse(iced::mouse::Event::CursorMoved { .. }) = event {
            if let Some(pos) = cursor.position_in(bounds) {
                let nx = ((pos.x / bounds.width.max(1.0)) * 2.0 - 1.0).clamp(-1.0, 1.0);
                let ny = ((pos.y / bounds.height.max(1.0)) * 2.0 - 1.0).clamp(-1.0, 1.0);
                state.target = Some((nx, ny));
            } else {
                state.target = None;
            }
            return (canvas::event::Status::Captured, None);
        }
        (canvas::event::Status::Ignored, None)
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let pad = 34.0;
        let open_scale = 0.86 + 0.14 * self.open_ease.clamp(0.0, 1.0);
        let card = ((w.min(h) - pad * 2.0) * open_scale).max(80.0);

        // Gentle spring lerp + calm idle breathing float when cursor is away
        let (tx, ty) = state.target.unwrap_or_else(|| {
            (
                (self.ambient_t * 0.7).sin() * 0.12,
                (self.ambient_t * 0.55).cos() * 0.10,
            )
        });
        let (cx_prev, cy_prev) = state.smooth.get();
        let nx = cx_prev + (tx - cx_prev) * 0.22;
        let ny = cy_prev + (ty - cy_prev) * 0.22;
        state.smooth.set((nx, ny));
        let dist = (nx * nx + ny * ny).sqrt().min(1.4);

        // Push cover slightly backwards & tilt opposite to cursor
        let cx = w * 0.5 - nx * 14.0;
        let cy = h * 0.5 - ny * 14.0;
        let push_scale = 1.0 - dist * 0.032;
        let sx = push_scale * (1.0 - nx.abs() * 0.085);
        let sy = push_scale * (1.0 - ny.abs() * 0.085);
        let rot = Radians(-nx * ny * 0.068);

        // Ambient 3D shadow cast opposite to the pushed corner
        let sh_x = cx + nx * 18.0;
        let sh_y = cy + ny * 18.0 + 12.0;
        frame.with_save(|f| {
            f.translate(iced::Vector::new(sh_x, sh_y));
            f.rotate(rot);
            f.scale_nonuniform(iced::Vector::new(sx * 1.04, sy * 1.04));
            f.fill_rectangle(
                Point::new(-card * 0.5, -card * 0.5),
                Size::new(card, card),
                Color::from_rgba(0.0, 0.0, 0.0, 0.58 * self.open_ease),
            );
        });

        frame.with_save(|f| {
            f.translate(iced::Vector::new(cx, cy));
            f.rotate(rot);
            f.scale_nonuniform(iced::Vector::new(sx, sy));

            // Subtle pulsing accent rim glow behind artwork
            let glow_pulse = 0.38 + 0.14 * (self.ambient_t * 1.8).sin();
            f.fill_rectangle(
                Point::new(-card * 0.5 - 3.0, -card * 0.5 - 3.0),
                Size::new(card + 6.0, card + 6.0),
                Color::from_rgba(self.accent.r, self.accent.g, self.accent.b, glow_pulse * self.open_ease),
            );
            f.draw_image(
                iced::Rectangle::new(Point::new(-card * 0.5, -card * 0.5), Size::new(card, card)),
                canvas::Image::new(self.handle.clone()).filter_method(iced::widget::image::FilterMethod::Linear),
            );

            // Soft specular sheen near hovered corner
            if dist > 0.02 {
                let gx = nx * card * 0.25;
                let gy = ny * card * 0.25;
                let sheen_alpha = (0.04 + dist * 0.06).min(0.14) * self.open_ease;
                f.fill_rectangle(
                    Point::new(-card * 0.5 + gx.max(0.0), -card * 0.5 + gy.max(0.0)),
                    Size::new(card * 0.65, card * 0.65),
                    Color::from_rgba(1.0, 1.0, 1.0, sheen_alpha),
                );
            }
        });

        vec![frame.into_geometry()]
    }
}

struct EqBarsCanvas {
    t: f32,
    playing: bool,
    color: Color,
}

impl<Message> canvas::Program<Message> for EqBarsCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let count = 5;
        let gap = (w * 0.11).clamp(1.2, 2.5);
        let bar_w = ((w - gap * (count - 1) as f32) / count as f32).max(1.8);

        for i in 0..count {
            let norm = if self.playing {
                let phase = self.t + (i as f32) * 1.18;
                let wave = (phase.sin() * 0.5 + 0.5) * 0.62
                    + ((phase * 1.85 + 0.6).cos() * 0.5 + 0.5) * 0.38;
                wave.clamp(0.20, 1.0)
            } else {
                0.22 + ((i as f32) * 0.8).sin().abs() * 0.14
            };
            let bh = (h * norm).max(bar_w + 1.0);
            let x = (i as f32) * (bar_w + gap);
            let y = h - bh;
            let r = bar_w * 0.5;

            // Soft aura behind bar while playing
            if self.playing {
                frame.fill_rectangle(
                    Point::new(x - 0.6, y - 0.6),
                    Size::new(bar_w + 1.2, bh + 1.2),
                    Color::from_rgba(self.color.r, self.color.g, self.color.b, 0.18),
                );
            }
            frame.fill(
                &Path::circle(Point::new(x + r, y + r), r),
                self.color,
            );
            if bh > r {
                frame.fill_rectangle(
                    Point::new(x, y + r),
                    Size::new(bar_w, (bh - r).max(0.5)),
                    self.color,
                );
            }
        }
        vec![frame.into_geometry()]
    }
}

struct TransitionWaveCanvas {
    bars: u8,
    volume_curve: String,
    fx_effect: String,
    filter_mode: String,
    track_a_seed: u64,
    track_b_seed: u64,
    play_u: Option<f32>,
}

impl<Message> canvas::Program<Message> for TransitionWaveCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        if w <= 4.0 || h <= 4.0 {
            return vec![];
        }

        // Subtle dark stage background & center beat grid
        frame.fill_rectangle(
            Point::ORIGIN,
            Size::new(w, h),
            Color::from_rgb(0.09, 0.09, 0.11),
        );

        let grid_cols = (self.bars.max(2) * 2) as usize;
        for i in 1..grid_cols {
            let x = w * (i as f32 / grid_cols as f32);
            let line = Path::line(Point::new(x, 0.0), Point::new(x, h));
            frame.stroke(
                &line,
                Stroke::default()
                    .with_width(1.0)
                    .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.06)),
            );
        }

        let mid_y = h * 0.5;
        let divider = Path::line(Point::new(0.0, mid_y), Point::new(w, mid_y));
        frame.stroke(
            &divider,
            Stroke::default()
                .with_width(1.0)
                .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.12)),
        );

        // Dual Track A (top, warm amber/rose) & Track B (bottom, cyan/violet) waveform bars
        let bar_count = 48usize;
        let bar_step = w / bar_count as f32;
        for i in 0..bar_count {
            let t = i as f32 / (bar_count - 1) as f32;
            let amp_a = ((((i as u64 * 17 + self.track_a_seed) % 100) as f32) / 100.0 * 0.72
                + 0.22)
                * (1.0 - t * 0.55);
            let amp_b = ((((i as u64 * 31 + self.track_b_seed) % 100) as f32) / 100.0 * 0.72
                + 0.22)
                * (0.35 + t * 0.65);

            let ha = amp_a * (h * 0.34);
            let hb = amp_b * (h * 0.34);
            let x = i as f32 * bar_step + 1.0;
            let bw = (bar_step - 2.0).max(1.5);

            frame.fill_rectangle(
                Point::new(x, mid_y - 6.0 - ha),
                Size::new(bw, ha),
                Color::from_rgba(0.95, 0.68, 0.30, 0.78),
            );
            frame.fill_rectangle(
                Point::new(x, mid_y + 6.0),
                Size::new(bw, hb),
                Color::from_rgba(0.45, 0.62, 0.96, 0.78),
            );
        }

        // Crossfade curves: Outgoing (top -> down) and Incoming (bottom -> up)
        let mut out_pts = Vec::new();
        let mut in_pts = Vec::new();
        let steps = 32usize;
        for s in 0..=steps {
            let u = s as f32 / steps as f32;
            let x = u * w;
            let (out_lvl, in_lvl) = match self.volume_curve.as_str() {
                "Плавное" => (1.0 - u, u),
                "Нарастание" => ((1.0 - u * u).max(0.0), (u * u).min(1.0)),
                "Резкое" => (
                    if u < 0.65 { 1.0 } else { (1.0 - (u - 0.65) / 0.35).max(0.0) },
                    if u > 0.35 { ((u - 0.35) / 0.65).min(1.0) } else { 0.0 },
                ),
                _ => (
                    ((1.0 - u) * PI * 0.5).sin(),
                    (u * PI * 0.5).sin(),
                ),
            };
            let ya = (mid_y - 6.0) - out_lvl * (h * 0.38);
            let yb = (h - 10.0) - in_lvl * (h * 0.38);
            out_pts.push(Point::new(x, ya));
            in_pts.push(Point::new(x, yb));
        }

        for pair in out_pts.windows(2) {
            let seg = Path::line(pair[0], pair[1]);
            frame.stroke(
                &seg,
                Stroke::default()
                    .with_width(2.5)
                    .with_color(Color::from_rgb(0.96, 0.56, 0.76)),
            );
        }
        for pair in in_pts.windows(2) {
            let seg = Path::line(pair[0], pair[1]);
            frame.stroke(
                &seg,
                Stroke::default()
                    .with_width(2.5)
                    .with_color(Color::from_rgb(0.98, 0.84, 0.38)),
            );
        }

        // FX / Filter sweep intensity curve (vivid violet/cyan overlay)
        if self.fx_effect != "Нет" || self.filter_mode != "Нет" {
            let mut fx_pts = Vec::new();
            for s in 0..=steps {
                let u = s as f32 / steps as f32;
                let x = u * w;
                let env = if self.fx_effect != "Нет" {
                    (u * PI).sin().powf(0.85)
                } else {
                    u * 0.72
                };
                let yf = (mid_y + 2.0) - env * (h * 0.32);
                fx_pts.push(Point::new(x, yf));
            }
            for pair in fx_pts.windows(2) {
                let seg = Path::line(pair[0], pair[1]);
                frame.stroke(
                    &seg,
                    Stroke::default()
                        .with_width(2.0)
                        .with_color(Color::from_rgba(0.66, 0.42, 0.98, 0.85)),
                );
            }
        }

        if let Some(u) = self.play_u {
            let px = (u.clamp(0.0, 1.0) * w).clamp(1.0, w - 1.0);
            let playhead = Path::line(Point::new(px, 0.0), Point::new(px, h));
            frame.stroke(
                &playhead,
                Stroke::default()
                    .with_width(2.5)
                    .with_color(SpotifyPalette::BUTTON_ACTIVE),
            );
        }

        vec![frame.into_geometry()]
    }
}

impl App {
    pub fn view(&self) -> Element<'_, Message> {
        let top_bar = self.view_top_bar();
        let sidebar = self.view_sidebar();
        let center_panel = self.view_main_panel();

        let mut center_row = row![sidebar, center_panel]
            .spacing(Layout::PANEL_GAP)
            .height(Length::Fill);

        match self.right_panel {
            RightPanel::NowPlaying => center_row = center_row.push(self.view_now_playing_panel()),
            RightPanel::Queue => center_row = center_row.push(self.view_queue_panel()),
            RightPanel::MixEditor => center_row = center_row.push(self.view_mix_editor_panel()),
            RightPanel::None => {}
        }

        let main_shell: Element<'_, Message> = column![
            top_bar,
            container(center_row)
                .padding([0.0, Layout::PANEL_GAP])
                .height(Length::Fill),
            self.view_player_bar(),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into();

        let body: Element<'_, Message> = if self.show_connect_modal {
            stack![main_shell, self.view_connect_panel()]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            main_shell
        };

        let base: Element<'_, Message> = container(body)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(SpotifyPalette::SIDEBAR)),
                text_color: Some(SpotifyPalette::TEXT),
                ..Default::default()
            })
            .into();

        if let Some((url, title, subtitle)) = &self.cover_lightbox {
            let accent = self
                .cover_accents
                .get(url)
                .copied()
                .unwrap_or(SpotifyPalette::BUTTON_ACTIVE);
            let open_ease = 1.0 - (1.0 - self.lightbox_anim_t.clamp(0.0, 1.0)).powi(3);
            let art_widget: Element<'_, Message> = if let Some(handle) = self.covers.get(url) {
                Canvas::new(CoverTiltCanvas {
                    handle: handle.clone(),
                    accent,
                    open_ease,
                    ambient_t: self.anim_tick as f32 * 0.045,
                })
                .width(Length::Fixed(480.0))
                .height(Length::Fixed(480.0))
                .into()
            } else {
                self.cover_box(Some(url.as_str()), 400.0, 12.0)
            };

            let modal = mouse_area(
                container(
                    mouse_area(
                        column![
                            row![
                                column![
                                    text(truncate(title, 42))
                                        .size(20)
                                        .font(FONT_TITLE_EXTRABOLD)
                                        .color(SpotifyPalette::TEXT),
                                    text(truncate(subtitle, 48))
                                        .size(13)
                                        .color(SpotifyPalette::SUBTEXT),
                                ]
                                .spacing(3)
                                .width(Length::Fill),
                                button(icons::icon(icons::CLOSE_16, 16.0, SpotifyPalette::TEXT))
                                    .padding(8)
                                    .style(|_, status| button::Style {
                                        background: Some(Background::Color(
                                            if matches!(status, button::Status::Hovered) {
                                                Color::from_rgba(1.0, 1.0, 1.0, 0.16)
                                            } else {
                                                Color::from_rgba(1.0, 1.0, 1.0, 0.08)
                                            },
                                        )),
                                        border: Border {
                                            radius: 16.0.into(),
                                            ..Default::default()
                                        },
                                        ..Default::default()
                                    })
                                    .on_press(Message::CloseCoverLightbox),
                            ]
                            .width(Length::Fixed(480.0))
                            .align_y(Alignment::Center),
                            art_widget,
                            text(self.tr(
                    "Наведите курсор на обложку • Esc или клик вне — закрыть",
                    "Hover over cover • Esc or click outside to close",
                ))
                                .size(11)
                                .color(SpotifyPalette::SUBTEXT),
                        ]
                        .spacing(12)
                        .align_x(Alignment::Center),
                    )
                    .on_press(Message::NoOp),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.80 * open_ease))),
                    ..Default::default()
                }),
            )
            .on_press(Message::CloseCoverLightbox);

            stack![base, modal].width(Length::Fill).height(Length::Fill).into()
        } else {
            base
        }
    }

    fn animated_equalizer<'a>(&self, size: f32) -> Element<'a, Message> {
        Canvas::new(EqBarsCanvas {
            t: self.anim_tick as f32 * 0.14,
            playing: self.is_playing,
            color: SpotifyPalette::BUTTON_ACTIVE,
        })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
    }

    fn cover_box<'a>(&self, url: Option<&str>, size: f32, radius: f32) -> Element<'a, Message> {
        if let Some(u) = url {
            let handle = if radius >= size * 0.45 {
                self.circle_covers.get(u).or_else(|| self.covers.get(u))
            } else if size <= 80.0 {
                self.thumb_covers.get(u).or_else(|| self.covers.get(u))
            } else {
                self.covers.get(u)
            };
            if let Some(handle) = handle {
                return container(
                    image(handle.clone())
                        .width(Length::Fixed(size))
                        .height(Length::Fixed(size))
                        .filter_method(image::FilterMethod::Linear)
                        .content_fit(ContentFit::Cover),
                )
                .width(Length::Fixed(size))
                .height(Length::Fixed(size))
                .clip(true)
                .style(move |_| container::Style {
                    border: Border {
                        radius: radius.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .into();
            }
        }

        container(icons::icon(
            icons::MUSIC_NOTE_16,
            (size * 0.4).clamp(14.0, 44.0),
            SpotifyPalette::SUBTEXT,
        ))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(SpotifyPalette::CARD)),
            border: Border {
                radius: radius.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
    }

    fn liked_cover_box<'a>(&self, size: f32, radius: f32) -> Element<'a, Message> {
        let grad = Linear::new(Radians(3.0 * PI / 4.0))
            .add_stop(0.0, SpotifyPalette::LIKED_TOP_LEFT)
            .add_stop(1.0, SpotifyPalette::LIKED_BOTTOM_RIGHT);

        container(icons::icon(
            icons::HEART_FILLED_16,
            (size * 0.42).clamp(16.0, 68.0),
            SpotifyPalette::TEXT,
        ))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(Background::Gradient(grad.into())),
            border: Border {
                radius: radius.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
    }

    fn gradient_placeholder_cover<'a>(
        &self,
        accent: Color,
        size: f32,
        radius: f32,
    ) -> Element<'a, Message> {
        let top = Color::from_rgb(
            (accent.r * 1.65).min(0.85),
            (accent.g * 1.65).min(0.85),
            (accent.b * 1.65).min(0.85),
        );
        let bottom = Color::from_rgb(
            (accent.r * 0.45).max(0.08),
            (accent.g * 0.45).max(0.08),
            (accent.b * 0.45).max(0.08),
        );
        let grad = Linear::new(Radians(3.0 * PI / 4.0))
            .add_stop(0.0, top)
            .add_stop(1.0, bottom);

        container(icons::icon(
            icons::MUSIC_NOTE_16,
            (size * 0.38).clamp(14.0, 42.0),
            Color::from_rgba(1.0, 1.0, 1.0, 0.85),
        ))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(Background::Gradient(grad.into())),
            border: Border {
                radius: radius.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
    }

    fn playlist_cover<'a>(&self, pl: &Playlist, size: f32, radius: f32) -> Element<'a, Message> {
        if pl.id == "liked" {
            self.liked_cover_box(size, radius)
        } else if let Some(u) = pl.image_url.as_deref() {
            if self.covers.contains_key(u) {
                return self.cover_box(Some(u), size, radius);
            }
            self.gradient_placeholder_cover(pl.accent, size, radius)
        } else {
            self.gradient_placeholder_cover(pl.accent, size, radius)
        }
    }

    // --- 1. TOP GLOBAL NAVIGATION BAR (64px) ---
    fn view_top_bar(&self) -> Element<'_, Message> {
        let logo_btn = button(
            image(iced::widget::image::Handle::from_bytes(APP_LOGO_TOPBAR_PNG))
                .width(Length::Fixed(32.0))
                .height(Length::Fixed(32.0))
                .filter_method(image::FilterMethod::Linear)
                .content_fit(iced::ContentFit::Contain),
        )
        .padding([4, 8])
        .style(|_, _| button::Style {
            background: None,
            ..Default::default()
        })
        .on_press(Message::Navigate(Route::Home));

        let back_btn = nav_chevron_btn(icons::CHEVRON_LEFT, !self.history.is_empty(), Message::GoBack);
        let fwd_btn = nav_chevron_btn(
            icons::CHEVRON_RIGHT,
            !self.forward_history.is_empty(),
            Message::GoForward,
        );

        let home_active = self.route == Route::Home && !self.show_connect_modal;
        let home_btn = button(icons::icon(
            if home_active {
                icons::HOME_FILLED
            } else {
                icons::HOME_OUTLINE
            },
            22.0,
            if home_active {
                SpotifyPalette::TEXT
            } else {
                SpotifyPalette::SUBTEXT
            },
        ))
        .width(Length::Fixed(48.0))
        .height(Length::Fixed(48.0))
        .style(|_, status| {
            let bg = if matches!(status, button::Status::Hovered) {
                SpotifyPalette::HIGHLIGHT_ELEVATED
            } else {
                SpotifyPalette::NAV_PILL
            };
            button::Style {
                background: Some(Background::Color(bg)),
                border: Border {
                    radius: 24.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        })
        .on_press(Message::Navigate(Route::Home));

        let browse_active = self.route == Route::Search && self.search_query.trim().is_empty();
        let search_input = with_paste(
            text_input(
                self.tr("Что хочешь включить?", "What do you want to play?"),
                &self.search_query,
            )
                .on_input(Message::SearchChanged)
                .on_submit(Message::SubmitSearch)
                .padding([8, 6])
                .size(14)
                .font(FONT_UI)
                .width(Length::Fill)
                .style(|_, _| text_input::Style {
                    background: Background::Color(Color::TRANSPARENT),
                    border: Border::default(),
                    icon: SpotifyPalette::SUBTEXT,
                    placeholder: SpotifyPalette::SUBTEXT,
                    value: SpotifyPalette::TEXT,
                    selection: SpotifyPalette::BUTTON,
                }),
            &self.search_query,
            Message::SearchChanged,
        );

        let browse_btn = button(icons::icon(
            if browse_active {
                icons::BROWSE_FILLED
            } else {
                icons::BROWSE_OUTLINE
            },
            18.0,
            if browse_active {
                SpotifyPalette::TEXT
            } else {
                SpotifyPalette::SUBTEXT
            },
        ))
        .padding([6, 8])
        .style(|_, _| button::Style {
            background: None,
            ..Default::default()
        })
        .on_press(Message::Navigate(Route::Search));

        let search_pill = container(
            row![
                icons::icon(icons::SEARCH_24, 22.0, SpotifyPalette::SUBTEXT),
                search_input,
                container(vertical_rule(1)).height(Length::Fixed(22.0)),
                browse_btn,
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .width(Length::Fixed(440.0))
        .height(Length::Fixed(48.0))
        .padding([0, 14])
        .align_y(Alignment::Center)
        .style(|_| container::Style {
            background: Some(Background::Color(SpotifyPalette::NAV_PILL)),
            border: Border {
                radius: 24.0.into(),
                width: 1.0,
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.06),
            },
            ..Default::default()
        });

        let bell_btn = button(icons::icon(icons::BELL_16, 16.0, SpotifyPalette::SUBTEXT))
            .width(Length::Fixed(34.0))
            .height(Length::Fixed(34.0))
            .style(|_, status| button::Style {
                background: Some(Background::Color(
                    if matches!(status, button::Status::Hovered) {
                        SpotifyPalette::NAV_PILL
                    } else {
                        Color::TRANSPARENT
                    },
                )),
                border: Border {
                    radius: 17.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_press(Message::ToggleConnectModal);

        let initial = self
            .user_profile
            .as_ref()
            .and_then(|p| p.display_name.chars().next())
            .unwrap_or('S')
            .to_uppercase()
            .to_string();

        let avatar_circle: Element<'_, Message> = if let Some(handle) = self
            .user_profile
            .as_ref()
            .and_then(|p| p.avatar_url.as_ref())
            .and_then(|u| self.circle_covers.get(u).or_else(|| self.covers.get(u)))
        {
            container(
                image(handle.clone())
                    .width(Length::Fixed(28.0))
                    .height(Length::Fixed(28.0))
                    .filter_method(image::FilterMethod::Linear)
                    .content_fit(ContentFit::Cover),
            )
            .width(Length::Fixed(28.0))
            .height(Length::Fixed(28.0))
            .clip(true)
            .style(|_| container::Style {
                border: Border {
                    radius: 14.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into()
        } else {
            container(
                text(initial)
                    .size(13)
                    .font(FONT_UI_BOLD)
                    .color(SpotifyPalette::SIDEBAR),
            )
            .width(Length::Fixed(28.0))
            .height(Length::Fixed(28.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgb(0.68, 0.45, 0.92))),
                border: Border {
                    radius: 14.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into()
        };

        let avatar_ring = container(avatar_circle)
            .padding(2)
            .style(move |_| container::Style {
                border: Border {
                    radius: 16.0.into(),
                    width: if self.user_profile.is_some() { 1.5 } else { 0.0 },
                    color: SpotifyPalette::BUTTON_ACTIVE,
                },
                ..Default::default()
            });

        let account_pill = button(
            row![
                avatar_ring,
                text(truncate(&self.auth_status, 20))
                    .size(12)
                    .font(FONT_UI_BOLD)
                    .color(if self.user_profile.is_some() {
                        SpotifyPalette::TEXT
                    } else {
                        SpotifyPalette::BUTTON_ACTIVE
                    }),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([5, 12])
        .style(|_, status| {
            let bg = if matches!(status, button::Status::Hovered) {
                SpotifyPalette::HIGHLIGHT_ELEVATED
            } else {
                SpotifyPalette::NAV_PILL
            };
            button::Style {
                background: Some(Background::Color(bg)),
                border: Border {
                    radius: 20.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        })
        .on_press(Message::ToggleConnectModal);

        let win_btn = |svg_bytes: &'static [u8], is_close: bool, msg: Message| {
            button(
                container(icons::icon(svg_bytes, 14.0, SpotifyPalette::TEXT))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fixed(42.0))
            .height(Length::Fixed(34.0))
            .padding(0)
            .style(move |_, status| {
                let bg = match (is_close, status) {
                    (true, button::Status::Hovered | button::Status::Pressed) => {
                        Color::from_rgb(0.91, 0.07, 0.14)
                    }
                    (false, button::Status::Hovered | button::Status::Pressed) => {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.12)
                    }
                    _ => Color::TRANSPARENT,
                };
                button::Style {
                    background: Some(Background::Color(bg)),
                    border: Border {
                        radius: 6.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            })
            .on_press(msg)
        };

        let drag_space_left = mouse_area(Space::new(Length::Fill, Length::Fixed(44.0)))
            .on_press(Message::WindowDrag);
        let drag_space_right = mouse_area(Space::new(Length::Fill, Length::Fixed(44.0)))
            .on_press(Message::WindowDrag);

        let window_controls = row![
            win_btn(icons::WIN_MINIMIZE, false, Message::WindowMinimize),
            win_btn(
                if self.window_maximized {
                    icons::WIN_RESTORE
                } else {
                    icons::WIN_MAXIMIZE
                },
                false,
                Message::WindowToggleMaximize,
            ),
            win_btn(icons::WIN_CLOSE, true, Message::WindowClose),
        ]
        .spacing(2)
        .align_y(Alignment::Center);

        container(
            row![
                row![logo_btn, back_btn, fwd_btn, drag_space_left]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .width(Length::FillPortion(2)),
                row![home_btn, search_pill]
                    .spacing(8)
                    .align_y(Alignment::Center),
                row![
                    drag_space_right,
                    bell_btn,
                    account_pill,
                    container(vertical_rule(1)).height(Length::Fixed(18.0)),
                    window_controls,
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Length::FillPortion(2)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .height(Length::Fixed(Layout::TOP_BAR_HEIGHT))
        .padding([8, 12])
        .into()
    }

    // --- 2. LEFT SIDEBAR ("Your Library", 280px or 72px collapsed) ---
    fn view_sidebar(&self) -> Element<'_, Message> {
        if self.sidebar_collapsed {
            let expand_btn = button(icons::icon(icons::LIBRARY_24, 24.0, SpotifyPalette::SUBTEXT))
                .padding(12)
                .style(|_, _| button::Style {
                    background: None,
                    ..Default::default()
                })
                .on_press(Message::ToggleSidebar);

            let mut thumbs = column![].spacing(8).align_x(Alignment::Center);
            for (idx, pl) in self.playlists.iter().enumerate() {
                let selected = self.route == Route::Playlist(idx);
                let btn = button(self.playlist_cover(pl, 48.0, 4.0))
                    .padding(4)
                    .style(move |_, status| {
                        let bg = if selected {
                            SpotifyPalette::TINT_ACTIVE
                        } else if matches!(status, button::Status::Hovered) {
                            SpotifyPalette::TINT_SUBTLE
                        } else {
                            Color::TRANSPARENT
                        };
                        button::Style {
                            background: Some(Background::Color(bg)),
                            border: Border {
                                radius: 6.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }
                    })
                    .on_press(Message::Navigate(Route::Playlist(idx)));
                thumbs = thumbs.push(btn);
            }

            return container(
                column![
                    expand_btn,
                    scrollable(thumbs)
                        .height(Length::Fill)
                        .style(spotify_scrollbar_style)
                ]
                .spacing(8)
                .padding([8, 6])
                .align_x(Alignment::Center),
            )
            .width(Length::Fixed(Layout::SIDEBAR_COLLAPSED_WIDTH))
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(SpotifyPalette::MAIN)),
                border: Border {
                    radius: Layout::PANEL_RADIUS.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into();
        }

        let header = row![
            button(
                row![
                    icons::icon(icons::LIBRARY_24, 22.0, SpotifyPalette::SUBTEXT),
                    text(self.tr("Моя медиатека", "Your Library"))
                        .size(15)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::SUBTEXT),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([4, 4])
            .style(|_, _| button::Style {
                background: None,
                ..Default::default()
            })
            .on_press(Message::ToggleSidebar),
            Space::with_width(Length::Fill),
            button(icons::icon(icons::SYNC_16, 15.0, SpotifyPalette::SUBTEXT))
                .padding(7)
                .style(|_, status| button::Style {
                    background: Some(Background::Color(
                        if matches!(status, button::Status::Hovered) {
                            SpotifyPalette::NAV_PILL
                        } else {
                            Color::TRANSPARENT
                        },
                    )),
                    border: Border {
                        radius: 16.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Message::SyncNow),
            button(icons::icon(icons::PLUS_16, 16.0, SpotifyPalette::SUBTEXT))
                .padding(8)
                .style(|_, status| button::Style {
                    background: Some(Background::Color(
                        if matches!(status, button::Status::Hovered) {
                            SpotifyPalette::NAV_PILL
                        } else {
                            Color::TRANSPARENT
                        },
                    )),
                    border: Border {
                        radius: 16.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Message::ToggleConnectModal),
        ]
        .align_y(Alignment::Center);

        let chips = row![
            filter_chip(
                self.tr("Плейлисты", "Playlists"),
                self.library_filter == LibraryFilter::Playlists,
                LibraryFilter::Playlists,
            ),
            filter_chip(
                self.tr("Исполнители", "Artists"),
                self.library_filter == LibraryFilter::Artists,
                LibraryFilter::Artists,
            ),
            filter_chip(
                self.tr("Альбомы", "Albums"),
                self.library_filter == LibraryFilter::Albums,
                LibraryFilter::Albums,
            ),
        ]
        .spacing(5);

        let lib_filter_row = row![
            icons::icon(icons::SEARCH_16, 15.0, SpotifyPalette::SUBTEXT),
            with_paste(
                text_input(
                    self.tr("Поиск в медиатеке", "Search in Your Library"),
                    &self.library_search,
                )
                    .on_input(Message::LibrarySearchChanged)
                    .padding([4, 6])
                    .size(12)
                    .width(Length::Fill)
                    .style(|_, _| text_input::Style {
                        background: Background::Color(Color::TRANSPARENT),
                        border: Border::default(),
                        icon: SpotifyPalette::SUBTEXT,
                        placeholder: SpotifyPalette::SUBTEXT,
                        value: SpotifyPalette::TEXT,
                        selection: SpotifyPalette::BUTTON,
                    }),
                &self.library_search,
                Message::LibrarySearchChanged,
            ),
            text(self.tr("Недавние", "Recents")).size(12).color(SpotifyPalette::SUBTEXT),
        ]
        .spacing(6)
        .padding([0, 4])
        .align_y(Alignment::Center);

        let lib_q = self.library_search.trim().to_lowercase();
        let mut items = column![].spacing(2);

        let show_playlists = matches!(self.library_filter, LibraryFilter::All | LibraryFilter::Playlists);
        let show_artists = matches!(self.library_filter, LibraryFilter::All | LibraryFilter::Artists);
        let show_albums = self.library_filter == LibraryFilter::Albums;

        if show_playlists {
            for (idx, pl) in self.playlists.iter().enumerate() {
                if !lib_q.is_empty()
                    && !pl.name.to_lowercase().contains(&lib_q)
                    && !pl.owner.to_lowercase().contains(&lib_q)
                {
                    continue;
                }
                let is_selected = self.route == Route::Playlist(idx);
                let is_playing_here = self.is_playing
                    && matches!(
                        self.active_source,
                        Some(TrackSource::Playlist(p, _)) if p == idx
                    );

                let title_color = if is_playing_here {
                    SpotifyPalette::BUTTON_ACTIVE
                } else {
                    SpotifyPalette::TEXT
                };

                let sub_text = if pl.id == "liked" {
                    format!(
                        "{} • {} {}",
                        self.tr("Плейлист", "Playlist"),
                        pl.tracks.len(),
                        self.tr("треков", "songs")
                    )
                } else if pl.id.starts_with("mix:") {
                    format!(
                        "{} • {} {}",
                        self.tr("Для вас", "Made for you"),
                        pl.tracks.len(),
                        self.tr("треков", "songs")
                    )
                } else {
                    format!("{} • {}", self.tr("Плейлист", "Playlist"), truncate(&pl.owner, 18))
                };

                let info = column![
                    text(truncate(&pl.name, 22))
                        .size(14)
                        .font(FONT_UI_BOLD)
                        .color(title_color),
                    text(sub_text)
                        .size(12)
                        .font(FONT_UI)
                        .color(SpotifyPalette::SUBTEXT),
                ]
                .spacing(3)
                .width(Length::Fill);

                let mut row_content = row![self.playlist_cover(pl, 48.0, 4.0), info]
                    .spacing(12)
                    .align_y(Alignment::Center)
                    .width(Length::Fill);

                if is_playing_here {
                    row_content = row_content.push(self.animated_equalizer(14.0));
                }

                let item_btn = button(row_content)
                    .width(Length::Fill)
                    .padding([7, 8])
                    .style(move |_, status| {
                        let bg = if is_selected {
                            SpotifyPalette::TINT_HOVER
                        } else if matches!(status, button::Status::Hovered) {
                            SpotifyPalette::TINT_SUBTLE
                        } else {
                            Color::TRANSPARENT
                        };
                        button::Style {
                            background: Some(Background::Color(bg)),
                            border: Border {
                                radius: 6.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }
                    })
                    .on_press(Message::Navigate(Route::Playlist(idx)));

                items = items.push(item_btn);
            }
        }

        if show_artists && self.needs_follow_reauth {
            items = items.push(
                button(
                    text(self.tr(
                        "Обновить вход для точных подписок",
                        "Refresh login to sync followed artists",
                    ))
                        .size(12)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::BUTTON_ACTIVE),
                )
                .width(Length::Fill)
                .padding([6, 8])
                .style(|_, status| button::Style {
                    background: Some(Background::Color(
                        if matches!(status, button::Status::Hovered) {
                            SpotifyPalette::TINT_SUBTLE
                        } else {
                            Color::from_rgba(30.0 / 255.0, 215.0 / 255.0, 96.0 / 255.0, 0.08)
                        },
                    )),
                    border: Border {
                        radius: 6.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Message::StartLogin),
            );
        }

        let sidebar_artists: &[crate::model::ArtistSummary] = if !self.followed_artists.is_empty() {
            &self.followed_artists
        } else if self.needs_follow_reauth {
            &self.top_artists
        } else {
            &[]
        };

        if show_artists && !sidebar_artists.is_empty() {
            let artist_limit = if self.library_filter == LibraryFilter::All { 20 } else { 50 };
            for ar in sidebar_artists.iter().take(artist_limit) {
                if !lib_q.is_empty() && !ar.name.to_lowercase().contains(&lib_q) {
                    continue;
                }
                let is_sel = self.route == Route::Artist(ar.id.clone());
                let btn = button(
                    row![
                        self.cover_box(ar.image_url.as_deref(), 48.0, 24.0),
                        column![
                            text(truncate(&ar.name, 22))
                                .size(14)
                                .font(FONT_UI_BOLD)
                                .color(SpotifyPalette::TEXT),
                            text(self.tr("Исполнитель", "Artist")).size(12).color(SpotifyPalette::SUBTEXT),
                        ]
                        .spacing(3),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([7, 8])
                .style(move |_, status| {
                    let bg = if is_sel {
                        SpotifyPalette::TINT_HOVER
                    } else if matches!(status, button::Status::Hovered) {
                        SpotifyPalette::TINT_SUBTLE
                    } else {
                        Color::TRANSPARENT
                    };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        border: Border {
                            radius: 6.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                })
                .on_press(Message::OpenArtist(ar.id.clone()));
                items = items.push(btn);
            }
        }

        if show_albums {
            let mut seen_al = std::collections::HashSet::new();
            for al in &self.saved_albums {
                if al.id.is_empty() || !seen_al.insert(al.id.clone()) {
                    continue;
                }
                if !lib_q.is_empty()
                    && !al.name.to_lowercase().contains(&lib_q)
                    && !al.artist.to_lowercase().contains(&lib_q)
                {
                    continue;
                }
                let is_sel = self.route == Route::Album(al.id.clone());
                let btn = button(
                    row![
                        self.cover_box(al.image_url.as_deref(), 48.0, 4.0),
                        column![
                            text(truncate(&al.name, 22))
                                .size(14)
                                .font(FONT_UI_BOLD)
                                .color(SpotifyPalette::TEXT),
                            text(truncate(&format!("{} • {}", self.tr("Альбом", "Album"), al.artist), 24))
                                .size(12)
                                .color(SpotifyPalette::SUBTEXT),
                        ]
                        .spacing(3),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([7, 8])
                .style(move |_, status| {
                    let bg = if is_sel {
                        SpotifyPalette::TINT_HOVER
                    } else if matches!(status, button::Status::Hovered) {
                        SpotifyPalette::TINT_SUBTLE
                    } else {
                        Color::TRANSPARENT
                    };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        border: Border {
                            radius: 6.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                })
                .on_press(Message::OpenAlbum(al.id.clone()));
                items = items.push(btn);
            }
            for tr in self
                .playlists
                .iter()
                .flat_map(|p| p.tracks.iter())
                .chain(self.recent_tracks.iter())
            {
                let Some(aid) = &tr.album_id else { continue };
                if aid.is_empty() || !seen_al.insert(aid.clone()) {
                    continue;
                }
                if !lib_q.is_empty()
                    && !tr.album.to_lowercase().contains(&lib_q)
                    && !tr.artist.to_lowercase().contains(&lib_q)
                {
                    continue;
                }
                let is_sel = self.route == Route::Album(aid.clone());
                let btn = button(
                    row![
                        self.cover_box(tr.cover_url.as_deref(), 48.0, 4.0),
                        column![
                            text(truncate(&tr.album, 22))
                                .size(14)
                                .font(FONT_UI_BOLD)
                                .color(SpotifyPalette::TEXT),
                            text(truncate(&format!("{} • {}", self.tr("Альбом", "Album"), tr.artist), 24))
                                .size(12)
                                .color(SpotifyPalette::SUBTEXT),
                        ]
                        .spacing(3),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([7, 8])
                .style(move |_, status| {
                    let bg = if is_sel {
                        SpotifyPalette::TINT_HOVER
                    } else if matches!(status, button::Status::Hovered) {
                        SpotifyPalette::TINT_SUBTLE
                    } else {
                        Color::TRANSPARENT
                    };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        border: Border {
                            radius: 6.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                })
                .on_press(Message::OpenAlbum(aid.clone()));
                items = items.push(btn);
            }
        }

        container(
            column![
                header,
                chips,
                lib_filter_row,
                scrollable(items)
                    .height(Length::Fill)
                    .style(spotify_scrollbar_style),
            ]
            .spacing(10)
            .padding([12, 10]),
        )
        .width(Length::Fixed(Layout::SIDEBAR_WIDTH))
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(SpotifyPalette::MAIN)),
            border: Border {
                radius: Layout::PANEL_RADIUS.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
    }

    // --- 3. MAIN CONTENT PANEL ---
    fn view_main_panel(&self) -> Element<'_, Message> {
        let mut outer = column![];

        if let Some(notice) = &self.playback_notice {
            let mut banner_row = row![
                text(notice).size(13).font(FONT_UI_BOLD).color(SpotifyPalette::TEXT),
                Space::with_width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center);

            if self.auth_config.soloist_api_key.trim().is_empty() {
                banner_row = banner_row
                    .push(
                        button(
                            text("Get Soloist Key")
                                .size(12)
                                .font(FONT_UI_BOLD)
                                .color(SpotifyPalette::TEXT),
                        )
                        .padding([6, 14])
                        .style(|_, status| button::Style {
                            background: Some(Background::Color(
                                if matches!(status, button::Status::Hovered) {
                                    SpotifyPalette::HIGHLIGHT_ELEVATED
                                } else {
                                    SpotifyPalette::NAV_PILL
                                },
                            )),
                            border: Border {
                                radius: 16.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        })
                        .on_press(Message::OpenSoloistKeyPage),
                    )
                    .push(
                        button(
                            text("Enter Key")
                                .size(12)
                                .font(FONT_UI_BOLD)
                                .color(SpotifyPalette::SIDEBAR),
                        )
                        .padding([6, 16])
                        .style(|_, status| button::Style {
                            background: Some(Background::Color(
                                if matches!(status, button::Status::Hovered) {
                                    Color::from_rgb(59.0 / 255.0, 228.0 / 255.0, 119.0 / 255.0)
                                } else {
                                    SpotifyPalette::BUTTON_ACTIVE
                                },
                            )),
                            border: Border {
                                radius: 16.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        })
                        .on_press(Message::ToggleConnectModal),
                    );
            } else if self.engine.is_none() && !self.is_activating_audio {
                banner_row = banner_row.push(
                    button(
                        text("Start Soloist")
                            .size(12)
                            .font(FONT_UI_BOLD)
                            .color(SpotifyPalette::SIDEBAR),
                    )
                    .padding([6, 16])
                    .style(|_, status| button::Style {
                        background: Some(Background::Color(
                            if matches!(status, button::Status::Hovered) {
                                Color::from_rgb(59.0 / 255.0, 228.0 / 255.0, 119.0 / 255.0)
                            } else {
                                SpotifyPalette::BUTTON_ACTIVE
                            },
                        )),
                        border: Border {
                            radius: 16.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .on_press(Message::ActivateAudio),
                );
            }

            outer = outer.push(
                container(banner_row)
                    .width(Length::Fill)
                    .padding([10, 20])
                    .style(|_| container::Style {
                        background: Some(Background::Color(Color::from_rgba(
                            30.0 / 255.0,
                            215.0 / 255.0,
                            96.0 / 255.0,
                            0.18,
                        ))),
                        ..Default::default()
                    }),
            );
        }

        let scroll_pane: Element<'_, Message> = if self.route == Route::Lyrics {
            scrollable(self.view_lyrics())
                .id(self.lyrics_scroll_id.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(spotify_scrollbar_style)
                .into()
        } else {
            let content: Element<'_, Message> = match &self.route {
                Route::Home => self.view_home(),
                Route::ForYou => self.view_for_you(),
                Route::Search => self.view_search(),
                Route::Lyrics => self.view_lyrics(),
                Route::Video => self.view_video(),
                Route::Mix(idx) => self.view_mix(*idx),
                Route::Playlist(idx) => self.view_playlist(*idx),
                Route::ExternalPlaylist(id) => self.view_external_playlist(id),
                Route::Artist(id) => self.view_artist(id),
                Route::Album(id) => self.view_album(id),
            };
            let route_ease = 1.0 - (1.0 - self.route_anim_t.clamp(0.0, 1.0)).powi(3);
            let slide_y = (1.0 - route_ease) * 14.0;
            let wrapped_content: Element<'_, Message> = if slide_y > 0.25 {
                column![Space::with_height(slide_y), content].into()
            } else {
                content
            };
            scrollable(wrapped_content)
                .id(scrollable::Id::new("main-pane"))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(spotify_scrollbar_style)
                .into()
        };

        outer = outer
            .push(scroll_pane)
            .width(Length::Fill)
            .height(Length::Fill);

        let main_body: Element<'_, Message> = if self.route == Route::Lyrics {
            if let Some(banner) = self
                .now_playing
                .as_ref()
                .and_then(|t| t.cover_url.as_deref())
                .and_then(|u| self.banner_covers.get(u))
            {
                stack![
                    image(banner.clone())
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .filter_method(image::FilterMethod::Linear)
                        .content_fit(ContentFit::Cover),
                    outer,
                ]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
            } else {
                outer.into()
            }
        } else {
            outer.into()
        };

        let route_ease = 1.0 - (1.0 - self.route_anim_t.clamp(0.0, 1.0)).powi(3);
        let transition_veil = (1.0 - route_ease) * 0.34;
        let main_body: Element<'_, Message> = if transition_veil > 0.01 {
            stack![
                main_body,
                container(Space::new(Length::Fill, Length::Fill))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, transition_veil))),
                        ..Default::default()
                    }),
            ]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        } else {
            main_body
        };

        container(main_body)
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true)
            .style(|_| container::Style {
                background: Some(Background::Color(SpotifyPalette::MAIN)),
                border: Border {
                    radius: Layout::PANEL_RADIUS.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into()
    }

    fn shelf_playlist_card<'a>(&'a self, pl: &'a Playlist, click_msg: Message) -> Element<'a, Message> {
        let desc = if pl.description.trim().is_empty() {
            pl.owner.clone()
        } else {
            pl.description.clone()
        };
        button(
            column![
                self.playlist_cover(pl, 144.0, 6.0),
                text(truncate(&pl.name, 18))
                    .size(14)
                    .font(FONT_UI_BOLD)
                    .color(SpotifyPalette::TEXT),
                text(truncate(&desc, 36))
                    .size(12)
                    .font(FONT_UI)
                    .color(SpotifyPalette::SUBTEXT),
            ]
            .spacing(6),
        )
        .width(Length::Fill)
        .padding(10)
        .style(|_, status| button::Style {
            background: Some(Background::Color(
                if matches!(status, button::Status::Hovered) {
                    SpotifyPalette::NAV_PILL
                } else {
                    Color::TRANSPARENT
                },
            )),
            border: Border {
                radius: 6.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .on_press(click_msg)
        .into()
    }

    fn view_home(&self) -> Element<'_, Message> {
        let top_col = Color::from_rgb(
            (self.animated_accent.r * 0.65).max(0.08),
            (self.animated_accent.g * 0.65).max(0.11),
            (self.animated_accent.b * 0.65).max(0.14),
        );
        let hero_grad = Linear::new(Radians(PI))
            .add_stop(0.0, top_col)
            .add_stop(1.0, SpotifyPalette::MAIN);

        let filters = row![
            home_chip(
                self.tr("Все", "All"),
                self.home_filter == HomeFilter::All,
                HomeFilter::All
            ),
            home_chip(
                self.tr("Только для тебя", "Made for you"),
                self.home_filter == HomeFilter::ForYou,
                HomeFilter::ForYou,
            ),
            home_chip(
                self.tr("Музыка", "Music"),
                self.home_filter == HomeFilter::Music,
                HomeFilter::Music
            ),
            home_chip(
                self.tr("Подкасты", "Podcasts"),
                self.home_filter == HomeFilter::Podcasts,
                HomeFilter::Podcasts,
            ),
        ]
        .spacing(8);

        if self.home_filter == HomeFilter::ForYou {
            return column![
                container(filters)
                    .width(Length::Fill)
                    .padding(iced::Padding {
                        top: 20.0,
                        right: 24.0,
                        bottom: 4.0,
                        left: 24.0,
                    })
                    .style(move |_| container::Style {
                        background: Some(Background::Gradient(hero_grad.into())),
                        ..Default::default()
                    }),
                self.view_for_you_sections(),
            ]
            .into();
        }

        enum QuickItem<'a> {
            LocalPl(usize, &'a Playlist),
            DailyMix(usize, &'a Playlist),
            ExternalPl(&'a Playlist),
            Artist(&'a crate::model::ArtistSummary),
        }

        let mut quick_pool: Vec<QuickItem<'_>> = Vec::new();
        for (idx, pl) in self.playlists.iter().enumerate().take(3) {
            quick_pool.push(QuickItem::LocalPl(idx, pl));
        }
        if let Some(top26) = &self.top_2026 {
            quick_pool.push(QuickItem::ExternalPl(top26));
        }
        for (idx, pl) in self.daily_mixes.iter().enumerate().take(3) {
            if quick_pool.len() >= 6 {
                break;
            }
            if pl.id != "mix:top-2026" {
                quick_pool.push(QuickItem::DailyMix(idx, pl));
            }
        }
        for st in self.recommended_stations.iter().take(2) {
            if quick_pool.len() >= 7 {
                break;
            }
            quick_pool.push(QuickItem::ExternalPl(st));
        }
        for ar in self.top_artists.iter().take(3) {
            if quick_pool.len() >= 8 {
                break;
            }
            quick_pool.push(QuickItem::Artist(ar));
        }

        let cols_per_row = if self.right_panel == RightPanel::None { 4 } else { 2 };
        let mut quick_grid = column![].spacing(8);

        for chunk in quick_pool.iter().take(8).collect::<Vec<_>>().chunks(cols_per_row) {
            let mut r = row![].spacing(8);
            for (slot_i, qitem) in chunk.iter().enumerate() {
                let (card_key, cover_el, title_str, is_playing_here, click_msg, play_msg) =
                    match qitem {
                        QuickItem::LocalPl(idx, pl) => {
                            let idx = *idx;
                            let active = self.is_playing
                                && matches!(
                                    self.active_source,
                                    Some(TrackSource::Playlist(p, _)) if p == idx
                                );
                            (
                                format!("quick:pl:{idx}"),
                                self.playlist_cover(pl, 52.0, 4.0),
                                pl.name.clone(),
                                active,
                                Message::Navigate(Route::Playlist(idx)),
                                Some(Message::PlayPlaylistFromTop(idx)),
                            )
                        }
                        QuickItem::DailyMix(idx, pl) => {
                            let idx = *idx;
                            let active = self.is_playing
                                && matches!(
                                    self.active_source,
                                    Some(TrackSource::Mix(m, _)) if m == idx
                                );
                            (
                                format!("quick:mix:{idx}:{slot_i}"),
                                self.playlist_cover(pl, 52.0, 4.0),
                                pl.name.clone(),
                                active,
                                Message::Navigate(Route::Mix(idx)),
                                Some(Message::PlayMixFromTop(idx)),
                            )
                        }
                        QuickItem::ExternalPl(pl) => {
                            let active = self.is_playing
                                && matches!(
                                    &self.active_source,
                                    Some(TrackSource::ExternalPlaylist(cid, _)) if cid == &pl.id
                                );
                            (
                                format!("quick:ext:{}:{slot_i}", pl.id),
                                self.playlist_cover(pl, 52.0, 4.0),
                                pl.name.clone(),
                                active,
                                Message::OpenExternalPlaylist((*pl).clone()),
                                Some(Message::PlayExternalPlaylistFromTop(pl.id.clone())),
                            )
                        }
                        QuickItem::Artist(ar) => (
                            format!("quick:ar:{}:{}", ar.id, slot_i),
                            self.cover_box(ar.image_url.as_deref(), 52.0, 4.0),
                            ar.name.clone(),
                            false,
                            Message::OpenArtist(ar.id.clone()),
                            None,
                        ),
                    };

                let is_hovered = self.hovered_card_key.as_deref() == Some(card_key.as_str());
                let mut card_row = row![
                    cover_el,
                    text(truncate(&title_str, 24))
                        .size(13)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::TEXT)
                        .width(Length::Fill),
                ]
                .spacing(10)
                .align_y(Alignment::Center);

                if is_playing_here {
                    card_row = card_row.push(container(self.animated_equalizer(14.0)).padding([0, 12]));
                } else if is_hovered {
                    if let Some(pmsg) = play_msg {
                        card_row = card_row.push(
                            container(green_circle_play(32.0, 12.0, false, pmsg)).padding([0, 8]),
                        );
                    }
                }

                let card = mouse_area(
                    container(
                        button(card_row)
                            .width(Length::Fill)
                            .padding(0)
                            .style(move |_, _| button::Style {
                                background: Some(Background::Color(if is_hovered {
                                    SpotifyPalette::TINT_ACTIVE
                                } else {
                                    SpotifyPalette::TINT_SUBTLE
                                })),
                                border: Border {
                                    radius: 4.0.into(),
                                    ..Default::default()
                                },
                                ..Default::default()
                            })
                            .on_press(click_msg),
                    )
                    .width(Length::Fill)
                    .clip(true)
                    .style(|_| container::Style {
                        border: Border {
                            radius: 4.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                )
                .on_enter(Message::HoverCard(Some(card_key)))
                .on_exit(Message::HoverCard(None));

                r = r.push(card);
            }
            for _ in chunk.len()..cols_per_row {
                r = r.push(Space::with_width(Length::Fill));
            }
            quick_grid = quick_grid.push(r);
        }

        let hero_banner = container(column![filters, quick_grid].spacing(14))
            .width(Length::Fill)
            .padding([20, 24])
            .style(move |_| container::Style {
                background: Some(Background::Gradient(hero_grad.into())),
                ..Default::default()
            });

        let mut sections = column![hero_banner].spacing(16);
        let card_count = if self.right_panel == RightPanel::None { 5 } else { 4 };

        if self.home_filter == HomeFilter::Podcasts {
            if self.podcast_shows.is_empty() {
                sections = sections.push(
                    container(
                        column![
                            text(self.tr("Подкасты и шоу (сервер Spotify)", "Podcasts & Shows (Spotify server)"))
                                .size(22)
                                .font(FONT_TITLE_BOLD)
                                .color(SpotifyPalette::TEXT),
                            text(self.tr(
                                "Пока нет подписок на подкасты или не удалось получить шоу с сервера.",
                                "No followed podcasts yet or failed to fetch shows from server.",
                            ))
                                .size(14)
                                .color(SpotifyPalette::SUBTEXT),
                        ]
                        .spacing(8),
                    )
                    .padding([12, 24]),
                );
            } else {
                let mut show_row = row![].spacing(12);
                for sh in self.podcast_shows.iter().take(card_count) {
                    let url = sh
                        .external_url
                        .clone()
                        .unwrap_or_else(|| format!("https://open.spotify.com/show/{}", sh.id));
                    show_row = show_row.push(
                        button(
                            column![
                                self.cover_box(sh.image_url.as_deref(), 144.0, 6.0),
                                text(truncate(&sh.name, 18))
                                    .size(14)
                                    .font(FONT_UI_BOLD)
                                    .color(SpotifyPalette::TEXT),
                                text(truncate(&sh.publisher, 28))
                                    .size(12)
                                    .color(SpotifyPalette::SUBTEXT),
                            ]
                            .spacing(6),
                        )
                        .width(Length::Fill)
                        .padding(10)
                        .style(|_, status| button::Style {
                            background: Some(Background::Color(
                                if matches!(status, button::Status::Hovered) {
                                    SpotifyPalette::NAV_PILL
                                } else {
                                    Color::TRANSPARENT
                                },
                            )),
                            border: Border {
                                radius: 6.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        })
                        .on_press(Message::OpenShowUrl(url)),
                    );
                }
                sections = sections.push(
                    container(
                        column![
                            text(self.tr("Подкасты и шоу", "Podcasts & Shows"))
                                .size(22)
                                .font(FONT_TITLE_BOLD)
                                .color(SpotifyPalette::TEXT),
                            show_row,
                        ]
                        .spacing(12),
                    )
                    .padding([8, 24]),
                );
            }
            return sections
                .padding(iced::Padding {
                    top: 0.0,
                    right: 0.0,
                    bottom: 24.0,
                    left: 0.0,
                })
                .into();
        }

        // Section 1: Только для тебя, <Имя> (Топ-треки 2026 + персональные миксы)
        if !self.daily_mixes.is_empty() {
            let mut mix_cards = row![].spacing(12);
            for (idx, pl) in self.daily_mixes.iter().take(card_count).enumerate() {
                mix_cards = mix_cards.push(self.shelf_playlist_card(pl, Message::Navigate(Route::Mix(idx))));
            }
            for _ in self.daily_mixes.len().min(card_count)..card_count {
                mix_cards = mix_cards.push(Space::with_width(Length::Fill));
            }
            let for_you_name = self
                .user_profile
                .as_ref()
                .map(|p| {
                    if self.is_en() {
                        format!("Made for {}", p.display_name)
                    } else {
                        format!("Только для тебя, {}", p.display_name)
                    }
                })
                .unwrap_or_else(|| self.tr("Только для тебя", "Made for you").into());

            sections = sections.push(
                container(
                    column![
                        row![
                            button(
                                text(for_you_name)
                                    .size(22)
                                    .font(FONT_TITLE_BOLD)
                                    .color(SpotifyPalette::TEXT),
                            )
                            .padding(0)
                            .style(|_, _| button::Style {
                                background: None,
                                ..Default::default()
                            })
                            .on_press(Message::Navigate(Route::ForYou)),
                            Space::with_width(Length::Fill),
                            button(
                                text(self.tr("Показать все", "Show all"))
                                    .size(13)
                                    .font(FONT_UI_BOLD)
                                    .color(SpotifyPalette::SUBTEXT),
                            )
                            .padding([4, 8])
                            .style(|_, status| button::Style {
                                background: Some(Background::Color(
                                    if matches!(status, button::Status::Hovered) {
                                        SpotifyPalette::TINT_SUBTLE
                                    } else {
                                        Color::TRANSPARENT
                                    },
                                )),
                                border: Border {
                                    radius: 12.0.into(),
                                    ..Default::default()
                                },
                                ..Default::default()
                            })
                            .on_press(Message::Navigate(Route::ForYou)),
                        ]
                        .align_y(Alignment::Center),
                        mix_cards,
                    ]
                    .spacing(12),
                )
                .padding([8, 24]),
            );
        }

        // Section 2: Рекомендуемые станции (серверные радио-станции по артистам и трекам)
        if !self.recommended_stations.is_empty() {
            let mut st_cards = row![].spacing(12);
            let shown = self.recommended_stations.len().min(card_count);
            for st in self.recommended_stations.iter().take(card_count) {
                st_cards = st_cards.push(self.shelf_playlist_card(st, Message::OpenExternalPlaylist(st.clone())));
            }
            for _ in shown..card_count {
                st_cards = st_cards.push(Space::with_width(Length::Fill));
            }
            sections = sections.push(
                container(
                    column![
                        text(self.tr("Рекомендуемые станции", "Recommended stations"))
                            .size(22)
                            .font(FONT_TITLE_BOLD)
                            .color(SpotifyPalette::TEXT),
                        st_cards,
                    ]
                    .spacing(12),
                )
                .padding([8, 24]),
            );
        }

        // Section 3: Твои плейлисты и Итоги 2026
        if !self.playlists.is_empty() || self.top_2026.is_some() {
            let mut pl_cards = row![].spacing(12);
            let mut count_added = 0;
            if let Some(top26) = &self.top_2026 {
                pl_cards = pl_cards.push(self.shelf_playlist_card(top26, Message::OpenExternalPlaylist(top26.clone())));
                count_added += 1;
            }
            for (idx, pl) in self.playlists.iter().enumerate() {
                if count_added >= card_count {
                    break;
                }
                pl_cards = pl_cards.push(self.shelf_playlist_card(pl, Message::Navigate(Route::Playlist(idx))));
                count_added += 1;
            }
            for _ in count_added..card_count {
                pl_cards = pl_cards.push(Space::with_width(Length::Fill));
            }
            sections = sections.push(
                container(
                    column![
                        text(self.tr("Итоги 2026 и твои плейлисты", "Your 2026 Wrapped & Playlists"))
                            .size(22)
                            .font(FONT_TITLE_BOLD)
                            .color(SpotifyPalette::TEXT),
                        pl_cards,
                    ]
                    .spacing(12),
                )
                .padding([8, 24]),
            );
        }

        // Section 4: Популярные плейлисты (с сервера Spotify)
        if !self.featured_playlists.is_empty() {
            let mut feat_cards = row![].spacing(12);
            let shown = self.featured_playlists.len().min(card_count);
            for pl in self.featured_playlists.iter().take(card_count) {
                feat_cards = feat_cards.push(self.shelf_playlist_card(pl, Message::OpenExternalPlaylist(pl.clone())));
            }
            for _ in shown..card_count {
                feat_cards = feat_cards.push(Space::with_width(Length::Fill));
            }
            sections = sections.push(
                container(
                    column![
                        text(self.tr("Популярные подборки с сервера Spotify", "Popular playlists on Spotify"))
                            .size(22)
                            .font(FONT_TITLE_BOLD)
                            .color(SpotifyPalette::TEXT),
                        feat_cards,
                    ]
                    .spacing(12),
                )
                .padding([8, 24]),
            );
        }

        // Section 5: Недавние
        if !self.recent_tracks.is_empty() {
            let mut recent_row = row![].spacing(12);
            let shown = self.recent_tracks.len().min(card_count);
            for (idx, tr) in self.recent_tracks.iter().take(card_count).enumerate() {
                let card = button(
                    column![
                        self.cover_box(tr.cover_url.as_deref(), 144.0, 6.0),
                        text(truncate(&tr.title, 18))
                            .size(14)
                            .font(FONT_UI_BOLD)
                            .color(SpotifyPalette::TEXT),
                        text(truncate(&tr.artist, 20))
                            .size(12)
                            .font(FONT_UI)
                            .color(SpotifyPalette::SUBTEXT),
                    ]
                    .spacing(6),
                )
                .width(Length::Fill)
                .padding(10)
                .style(|_, status| button::Style {
                    background: Some(Background::Color(
                        if matches!(status, button::Status::Hovered) {
                            SpotifyPalette::NAV_PILL
                        } else {
                            Color::TRANSPARENT
                        },
                    )),
                    border: Border {
                        radius: 6.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Message::PlayFromSource(TrackSource::Recent(idx)));
                recent_row = recent_row.push(card);
            }
            for _ in shown..card_count {
                recent_row = recent_row.push(Space::with_width(Length::Fill));
            }

            sections = sections.push(
                container(
                    column![
                        text(self.tr("Недавние", "Recently played"))
                            .size(22)
                            .font(FONT_TITLE_BOLD)
                            .color(SpotifyPalette::TEXT),
                        recent_row,
                    ]
                    .spacing(12),
                )
                .padding([8, 24]),
            );
        }

        // Section 6: Твои любимые исполнители
        if !self.top_artists.is_empty() {
            let mut artist_cards = row![].spacing(12);
            let shown = self.top_artists.len().min(card_count);
            for ar in self.top_artists.iter().take(card_count) {
                let aid = ar.id.clone();
                let card = button(
                    column![
                        self.cover_box(ar.image_url.as_deref(), 144.0, 72.0),
                        text(truncate(&ar.name, 18))
                            .size(14)
                            .font(FONT_UI_BOLD)
                            .color(SpotifyPalette::TEXT),
                        text(self.tr("Исполнитель", "Artist")).size(12).color(SpotifyPalette::SUBTEXT),
                    ]
                    .spacing(6),
                )
                .width(Length::Fill)
                .padding(10)
                .style(|_, status| button::Style {
                    background: Some(Background::Color(
                        if matches!(status, button::Status::Hovered) {
                            SpotifyPalette::NAV_PILL
                        } else {
                            Color::TRANSPARENT
                        },
                    )),
                    border: Border {
                        radius: 6.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Message::OpenArtist(aid));
                artist_cards = artist_cards.push(card);
            }
            for _ in shown..card_count {
                artist_cards = artist_cards.push(Space::with_width(Length::Fill));
            }
            sections = sections.push(
                container(
                    column![
                        text(self.tr("Твои любимые исполнители", "Your favorite artists"))
                            .size(22)
                            .font(FONT_TITLE_BOLD)
                            .color(SpotifyPalette::TEXT),
                        artist_cards,
                    ]
                    .spacing(12),
                )
                .padding([8, 24]),
            );
        }

        sections
            .padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: 24.0,
                left: 0.0,
            })
            .into()
    }

    fn view_for_you_sections(&self) -> Element<'_, Message> {
        let card_count = if self.right_panel == RightPanel::None { 5 } else { 4 };
        let mut col = column![].spacing(18);

        if let Some(top26) = &self.top_2026 {
            let mut row26 = row![self.shelf_playlist_card(top26, Message::OpenExternalPlaylist(top26.clone()))]
                .spacing(12);
            if let Some(liked) = self.playlists.first() {
                row26 = row26.push(self.shelf_playlist_card(liked, Message::Navigate(Route::Playlist(0))));
                for _ in 2..card_count {
                    row26 = row26.push(Space::with_width(Length::Fill));
                }
            } else {
                for _ in 1..card_count {
                    row26 = row26.push(Space::with_width(Length::Fill));
                }
            }
            col = col.push(
                container(
                    column![
                        text(self.tr("Итоги 2026 года", "Your 2026 Wrapped"))
                            .size(22)
                            .font(FONT_TITLE_BOLD)
                            .color(SpotifyPalette::TEXT),
                        row26,
                    ]
                    .spacing(12),
                )
                .padding([8, 24]),
            );
        }

        if !self.daily_mixes.is_empty() {
            for chunk in self.daily_mixes.chunks(card_count) {
                let mut r = row![].spacing(12);
                for pl in chunk {
                    if let Some(orig_idx) = self.daily_mixes.iter().position(|m| m.id == pl.id) {
                        r = r.push(self.shelf_playlist_card(pl, Message::Navigate(Route::Mix(orig_idx))));
                    }
                }
                for _ in chunk.len()..card_count {
                    r = r.push(Space::with_width(Length::Fill));
                }
                col = col.push(container(r).padding([4, 24]));
            }
        }

        if !self.recommended_stations.is_empty() {
            let mut st_row = row![].spacing(12);
            let shown = self.recommended_stations.len().min(card_count);
            for st in self.recommended_stations.iter().take(card_count) {
                st_row = st_row.push(self.shelf_playlist_card(st, Message::OpenExternalPlaylist(st.clone())));
            }
            for _ in shown..card_count {
                st_row = st_row.push(Space::with_width(Length::Fill));
            }
            col = col.push(
                container(
                    column![
                        text(self.tr("Рекомендуемые станции для тебя", "Recommended stations for you"))
                            .size(22)
                            .font(FONT_TITLE_BOLD)
                            .color(SpotifyPalette::TEXT),
                        st_row,
                    ]
                    .spacing(12),
                )
                .padding([8, 24]),
            );
        }

        col.padding(iced::Padding {
            top: 0.0,
            right: 0.0,
            bottom: 24.0,
            left: 0.0,
        })
        .into()
    }

    fn view_for_you(&self) -> Element<'_, Message> {
        let title = self
            .user_profile
            .as_ref()
            .map(|p| {
                if self.is_en() {
                    format!("Made for {}", p.display_name)
                } else {
                    format!("Только для тебя, {}", p.display_name)
                }
            })
            .unwrap_or_else(|| self.tr("Только для тебя", "Made for you").into());
        let header_grad = Linear::new(Radians(PI))
            .add_stop(0.0, Color::from_rgb(0.10, 0.34, 0.24))
            .add_stop(1.0, SpotifyPalette::MAIN);
        let hero = container(
            column![
                text(self.tr("ПЕРСОНАЛЬНАЯ ВКЛАДКА SPOTIFY", "MADE FOR YOU"))
                    .size(11)
                    .font(FONT_UI_BOLD)
                    .color(SpotifyPalette::BUTTON_ACTIVE),
                text(title)
                    .size(34)
                    .font(FONT_TITLE_EXTRABOLD)
                    .color(SpotifyPalette::TEXT),
                text(self.tr(
                    "Твои топ-треки 2026, персональные миксы дня, открытия недели и станции с серверов Spotify",
                    "Your Top Songs 2026, Daily Mixes, Discover Weekly and recommended stations from Spotify",
                ))
                    .size(13)
                    .color(SpotifyPalette::SUBTEXT),
            ]
            .spacing(8),
        )
        .width(Length::Fill)
        .padding([28, 24])
        .style(move |_| container::Style {
            background: Some(Background::Gradient(header_grad.into())),
            ..Default::default()
        });

        column![hero, self.view_for_you_sections()]
            .spacing(12)
            .into()
    }

    fn lyric_line_spans<'a>(
        &self,
        lyr: &'a LyricsData,
        idx: usize,
        line: &'a LyricLine,
        lyr_pos: f32,
    ) -> Vec<iced::widget::text::Span<'a, Message, iced::Font>> {
        let span_color = |prog: f32| {
            let p = prog.clamp(0.0, 1.0);
            let vis = 1.0 - (1.0 - p).powi(2);
            if p <= 0.01 {
                Color::from_rgba(1.0, 1.0, 1.0, 0.22)
            } else if p < 0.99 {
                Color::from_rgba(
                    0.55 + 0.45 * vis,
                    1.0,
                    0.74 + 0.26 * vis,
                    0.75 + 0.25 * vis,
                )
            } else {
                Color::WHITE
            }
        };

        if !line.syllables.is_empty() {
            return line
                .syllables
                .iter()
                .map(|syl| {
                    let dur = (syl.end_secs - syl.start_secs).max(0.06);
                    let prog = ((lyr_pos - syl.start_secs) / dur).clamp(0.0, 1.0);
                    span::<Message, iced::Font>(&syl.text)
                        .color(span_color(prog))
                        .font(FONT_TITLE_EXTRABOLD)
                })
                .collect();
        }

        let t_start = line.time_secs.unwrap_or(lyr_pos);
        let t_next = lyr
            .lines
            .get(idx + 1)
            .and_then(|l| l.time_secs)
            .unwrap_or(t_start + 4.5);
        let gap = (t_next - t_start).max(0.8);
        let total_chars = line.text.chars().count().max(1) as f32;
        // Respect explicit LRC break timestamps; scale slow ballads cleanly instead of racing in 3s
        let vocal_window = if let Some(t_end) = line.end_secs {
            let raw_span = (t_end - t_start).clamp(0.8, 14.0);
            (raw_span * 0.86).max((total_chars * 0.08).min(raw_span))
        } else if gap <= 4.5 {
            let hi = (gap * 0.86).max(0.65);
            let lo = 0.9_f32.min(hi);
            (total_chars * 0.075).clamp(lo, hi)
        } else if total_chars >= 24.0 {
            let hi = (gap * 0.84).max(1.0);
            let lo = (total_chars * 0.11).min(hi);
            (gap * 0.72).clamp(lo, hi)
        } else {
            let hi = (gap.min(7.5) * 0.82).max(1.0);
            let lo = (total_chars * 0.16).min(gap * 0.80).min(hi);
            (gap * 0.60).clamp(lo, hi)
        }
        .max(0.6);
        let line_prog = ((lyr_pos - t_start) / vocal_window).clamp(0.0, 1.0);

        let words: Vec<&str> = line.text.split_inclusive(' ').collect();
        let mut acc_chars = 0.0_f32;
        words
            .into_iter()
            .map(|w| {
                let w_len = w.chars().count().max(1) as f32;
                let w_start = acc_chars / total_chars;
                acc_chars += w_len;
                let w_end = (acc_chars / total_chars).max(w_start + 0.04);
                let prog = ((line_prog - w_start) / (w_end - w_start)).clamp(0.0, 1.0);
                span::<Message, iced::Font>(w)
                    .color(span_color(prog))
                    .font(FONT_TITLE_EXTRABOLD)
            })
            .collect()
    }

    fn view_lyrics(&self) -> Element<'_, Message> {
        let Some(tr) = &self.now_playing else {
            return container(
                text(self.tr(
                    "Выберите трек, чтобы увидеть текст песни",
                    "Select a track to view lyrics",
                ))
                    .size(18)
                    .font(FONT_TITLE_BOLD)
                    .color(SpotifyPalette::SUBTEXT),
            )
            .width(Length::Fill)
            .padding(48)
            .into();
        };

        let bg_top = self.animated_accent;
        let bg_bot = Color::from_rgb(bg_top.r * 0.36, bg_top.g * 0.36, bg_top.b * 0.36);
        let grad = Linear::new(Radians(PI))
            .add_stop(0.0, Color::from_rgba(bg_top.r, bg_top.g, bg_top.b, 0.72))
            .add_stop(0.55, Color::from_rgba(bg_top.r * 0.5, bg_top.g * 0.5, bg_top.b * 0.5, 0.86))
            .add_stop(1.0, Color::from_rgba(bg_bot.r, bg_bot.g, bg_bot.b, 0.96));

        let ease = 1.0 - (1.0 - self.lyric_reveal_t.clamp(0.0, 1.0)).powi(3);

        let sec_unit = self.tr("с", "s");
        let offset_str = if self.lyric_offset_secs.abs() < 0.05 {
            format!("0.0{sec_unit}")
        } else {
            format!("{:+.1}{sec_unit}", self.lyric_offset_secs)
        };
        let mode_badge = match &self.lyrics {
            Some(l) if l.word_synced => self.tr("Пословно", "Word sync"),
            Some(l) if l.synced => self.tr("Построчно", "Line sync"),
            _ => self.tr("Текст", "Lyrics"),
        };
        let sync_btn = |lbl: &'static str, delta: f32| {
            button(
                text(lbl)
                    .size(11)
                    .font(FONT_UI_BOLD)
                    .color(SpotifyPalette::TEXT),
            )
            .padding([5, 10])
            .style(|_, status| button::Style {
                background: Some(Background::Color(
                    if matches!(status, button::Status::Hovered) {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.16)
                    } else {
                        Color::from_rgba(0.0, 0.0, 0.0, 0.28)
                    },
                )),
                border: Border {
                    radius: 12.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_press(Message::NudgeLyricOffset(delta))
        };

        let mut col = column![
            row![
                self.cover_box(tr.cover_url.as_deref(), 48.0, 6.0),
                column![
                    text(&tr.title)
                        .size(20)
                        .font(FONT_TITLE_EXTRABOLD)
                        .color(SpotifyPalette::TEXT),
                    text(format!("{} • {mode_badge}", tr.artist))
                        .size(13)
                        .font(FONT_UI_BOLD)
                        .color(Color::from_rgba(1.0, 1.0, 1.0, 0.72)),
                ]
                .spacing(3),
                Space::with_width(Length::Fill),
                sync_btn(self.tr("-0.2с", "-0.2s"), -0.2),
                button(
                    text(offset_str)
                        .size(11)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::TEXT),
                )
                .padding([5, 10])
                .style(|_, _| button::Style {
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.28))),
                    border: Border {
                        radius: 12.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Message::NudgeLyricOffset(0.0)),
                sync_btn(self.tr("+0.2с", "+0.2s"), 0.2),
                button(
                    text(self.tr("Закрыть", "Close"))
                        .size(12)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::TEXT),
                )
                .padding([7, 14])
                .style(|_, _| button::Style {
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.28))),
                    border: Border {
                        radius: 16.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Message::ToggleLyrics),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(14);

        if self.lyrics_loading {
            col = col.push(
                text(self.tr("Загружаем текст песни...", "Loading lyrics..."))
                    .size(24)
                    .font(FONT_TITLE_BOLD)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.65)),
            );
        } else if let Some(lyr) = &self.lyrics {
            let lyr_pos = self.lyric_pos();
            let active_idx = lyr.active_index(lyr_pos);
            let anchor_idx = active_idx.or_else(|| lyr.scroll_index(lyr_pos));
            for (idx, line) in lyr.lines.iter().enumerate() {
                let is_active = active_idx == Some(idx);
                let is_past = anchor_idx.is_some_and(|a| idx < a || (active_idx.is_none() && idx == a));
                let dist = anchor_idx.map(|a| idx.abs_diff(a)).unwrap_or(0);

                let line_content: Element<'_, Message> = if is_active {
                    let anim_size = 27.0 + 7.0 * ease;
                    let spans = self.lyric_line_spans(lyr, idx, line, lyr_pos);

                    container(
                        rich_text::<Message, iced::Theme, iced::Renderer>(spans).size(anim_size),
                    )
                    .padding(iced::Padding {
                        top: (1.0 - ease) * 8.0 + 6.0,
                        right: 14.0,
                        bottom: ease * 4.0 + 6.0,
                        left: 14.0,
                    })
                    .style(move |_| container::Style {
                        background: Some(Background::Color(Color::from_rgba(
                            1.0,
                            1.0,
                            1.0,
                            0.08 * ease,
                        ))),
                        border: Border {
                            radius: 10.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .into()
                } else {
                    let alpha = if is_past {
                        (0.30 - (dist as f32 * 0.04)).max(0.18)
                    } else {
                        match dist {
                            1 => 0.66,
                            2 => 0.46,
                            3 => 0.32,
                            _ => 0.22,
                        }
                    };
                    container(
                        text(&line.text)
                            .size(25)
                            .font(FONT_TITLE_EXTRABOLD)
                            .color(Color::from_rgba(1.0, 1.0, 1.0, alpha)),
                    )
                    .padding([4, 14])
                    .into()
                };

                if let Some(ts) = line.time_secs {
                    col = col.push(
                        button(line_content)
                            .width(Length::Fill)
                            .padding([2, 0])
                            .style(|_, status| button::Style {
                                background: Some(Background::Color(
                                    if matches!(status, button::Status::Hovered) {
                                        Color::from_rgba(1.0, 1.0, 1.0, 0.06)
                                    } else {
                                        Color::TRANSPARENT
                                    },
                                )),
                                border: Border {
                                    radius: 8.0.into(),
                                    ..Default::default()
                                },
                                ..Default::default()
                            })
                            .on_press(Message::Seek(ts)),
                    );
                } else {
                    col = col.push(container(line_content).padding([2, 0]));
                }
            }
        } else {
            col = col.push(
                text(self.tr(
                    "Похоже, у нас пока нет текста для этого трека.",
                    "Looks like we don't have lyrics for this track yet.",
                ))
                    .size(22)
                    .font(FONT_TITLE_BOLD)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.7)),
            );
        }

        container(col)
            .width(Length::Fill)
            .padding([28, 48])
            .style(move |_| container::Style {
                background: Some(Background::Gradient(grad.into())),
                ..Default::default()
            })
            .into()
    }

    fn view_mix_action_controls<'a>(&self, cid: &str) -> Element<'a, Message> {
        let mix_on = self.mix_enabled.contains(cid);
        let cid_toggle = cid.to_string();
        let mut r = row![
            button(
                row![
                    icons::icon(
                        icons::MIX_16,
                        18.0,
                        if mix_on {
                            SpotifyPalette::BUTTON_ACTIVE
                        } else {
                            SpotifyPalette::SUBTEXT
                        },
                    ),
                    text(self.tr("Микс", "Mix"))
                        .size(12)
                        .font(FONT_UI_BOLD)
                        .color(if mix_on {
                            SpotifyPalette::BUTTON_ACTIVE
                        } else {
                            SpotifyPalette::SUBTEXT
                        }),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .style(move |_, status| button::Style {
                background: Some(Background::Color(if mix_on {
                    Color::from_rgba(30.0 / 255.0, 215.0 / 255.0, 96.0 / 255.0, 0.14)
                } else if matches!(status, button::Status::Hovered) {
                    SpotifyPalette::TINT_SUBTLE
                } else {
                    Color::TRANSPARENT
                })),
                border: Border {
                    radius: 16.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_press(Message::ToggleCollectionMix(cid_toggle)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if mix_on {
            let cid_sort = cid.to_string();
            let cid_auto = cid.to_string();
            r = r
                .push(
                    button(
                        text(self.tr("Умный порядок (BPM/Key)", "Smart order (BPM/Key)"))
                            .size(12)
                            .font(FONT_UI_BOLD)
                            .color(SpotifyPalette::TEXT),
                    )
                    .padding([6, 12])
                    .style(|_, status| button::Style {
                        background: Some(Background::Color(
                            if matches!(status, button::Status::Hovered) {
                                SpotifyPalette::HIGHLIGHT_ELEVATED
                            } else {
                                SpotifyPalette::NAV_PILL
                            },
                        )),
                        border: Border {
                            radius: 16.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .on_press(Message::SmartOrderMix(cid_sort)),
                )
                .push(
                    button(
                        text(self.tr("Авто-переходы", "Auto transitions"))
                            .size(12)
                            .font(FONT_UI_BOLD)
                            .color(SpotifyPalette::TEXT),
                    )
                    .padding([6, 12])
                    .style(|_, status| button::Style {
                        background: Some(Background::Color(
                            if matches!(status, button::Status::Hovered) {
                                SpotifyPalette::HIGHLIGHT_ELEVATED
                            } else {
                                SpotifyPalette::NAV_PILL
                            },
                        )),
                        border: Border {
                            radius: 16.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .on_press(Message::AutoConfigureAllMix(cid_auto)),
                );
        }

        r.into()
    }

    fn view_mix(&self, mix_idx: usize) -> Element<'_, Message> {
        let Some(pl) = self.daily_mixes.get(mix_idx) else {
            return container(text(self.tr("Микс не найден", "Mix not found")))
                .padding(24)
                .into();
        };

        let header_grad = Linear::new(Radians(PI))
            .add_stop(0.0, pl.accent)
            .add_stop(1.0, SpotifyPalette::MAIN);

        let cover = self.playlist_cover(pl, 196.0, 6.0);
        let mut meta_col = column![
            text(self.tr("Только для вас", "Made for you"))
                .size(13)
                .font(FONT_UI_BOLD)
                .color(SpotifyPalette::TEXT),
            text(truncate(&pl.name, 36))
                .size(46)
                .font(FONT_TITLE_EXTRABOLD)
                .color(SpotifyPalette::TEXT),
        ]
        .spacing(8);

        if !pl.description.trim().is_empty() {
            meta_col = meta_col.push(
                text(truncate(&pl.description, 110))
                    .size(13)
                    .font(FONT_UI)
                    .color(SpotifyPalette::SUBTEXT),
            );
        }

        let mix_on = self.mix_enabled.contains(&pl.id);
        meta_col = meta_col.push(
            text(if mix_on {
                format!(
                    "Spotify • {} • {} {}, {}",
                    self.tr("Микс", "Mix"),
                    pl.tracks.len(),
                    self.tr("треков", "songs"),
                    format_total_duration(&pl.tracks)
                )
            } else {
                format!(
                    "Spotify • {} {}, {}",
                    pl.tracks.len(),
                    self.tr("треков", "songs"),
                    format_total_duration(&pl.tracks)
                )
            })
            .size(13)
            .font(FONT_UI_BOLD)
            .color(SpotifyPalette::TEXT),
        );

        let hero = container(row![cover, meta_col].spacing(24).align_y(Alignment::End))
            .width(Length::Fill)
            .padding([28, 24])
            .style(move |_| container::Style {
                background: Some(Background::Gradient(header_grad.into())),
                ..Default::default()
            });

        let is_mix_playing = self.is_playing
            && matches!(
                self.active_source,
                Some(TrackSource::Mix(m, _)) if m == mix_idx
            );

        let action_bar = container(
            row![
                green_circle_play(
                    56.0,
                    24.0,
                    is_mix_playing,
                    Message::PlayMixFromTop(mix_idx),
                ),
                button(icons::icon(
                    icons::SHUFFLE_16,
                    22.0,
                    if self.shuffle {
                        SpotifyPalette::BUTTON_ACTIVE
                    } else {
                        SpotifyPalette::SUBTEXT
                    },
                ))
                .padding(8)
                .style(|_, _| button::Style {
                    background: None,
                    ..Default::default()
                })
                .on_press(Message::ToggleShuffle),
                self.view_mix_action_controls(&pl.id),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
        )
        .padding([16, 24]);

        let table = self.view_collection_table(
            &pl.id,
            &pl.tracks,
            move |tr_idx| TrackSource::Mix(mix_idx, tr_idx),
            move |tr_idx| {
                matches!(
                    self.active_source,
                    Some(TrackSource::Mix(m, t)) if m == mix_idx && t == tr_idx
                )
            },
            None,
        );

        column![
            hero,
            action_bar,
            container(table).padding(iced::Padding {
                top: 0.0,
                right: 12.0,
                bottom: 28.0,
                left: 12.0,
            }),
        ]
        .into()
    }

    fn view_collection_table<'a>(
        &'a self,
        collection_id: &str,
        tracks: &'a [Track],
        make_source: impl Fn(usize) -> TrackSource + 'a,
        is_current_fn: impl Fn(usize) -> bool + 'a,
        like_pl_idx: Option<usize>,
    ) -> Element<'a, Message> {
        if !self.mix_enabled.contains(collection_id) {
            return self.view_track_table(tracks, make_source, is_current_fn, like_pl_idx);
        }

        let table_header = row![
            text("#")
                .size(12)
                .color(SpotifyPalette::SUBTEXT)
                .width(Length::Fixed(34.0)),
            text(self.tr("Название", "Title"))
                .size(12)
                .color(SpotifyPalette::SUBTEXT)
                .width(Length::FillPortion(6)),
            text("BPM")
                .size(12)
                .color(SpotifyPalette::SUBTEXT)
                .width(Length::Fixed(64.0)),
            button(
                text(if self.mix_standard_key {
                    self.tr("Ключ (Станд.)", "Key (Std)")
                } else {
                    self.tr("Тональность", "Camelot")
                })
                .size(12)
                .color(SpotifyPalette::SUBTEXT),
            )
            .padding(0)
            .width(Length::Fixed(84.0))
            .style(|_, _| button::Style {
                background: None,
                ..Default::default()
            })
            .on_press(Message::ToggleKeyNotation),
            container(icons::icon(icons::CLOCK_16, 15.0, SpotifyPalette::SUBTEXT))
                .width(Length::Fixed(56.0))
                .align_x(Alignment::End),
        ]
        .padding([6, 16])
        .align_y(Alignment::Center);

        let mut rows = column![
            table_header,
            container(horizontal_rule(1)).padding([0, 12]),
        ]
        .spacing(4);

        for (tr_idx, tr) in tracks.iter().enumerate() {
            let is_current = is_current_fn(tr_idx);
            let is_hovered = self.hovered_track_row == Some(tr_idx);
            let title_color = if is_current {
                SpotifyPalette::BUTTON_ACTIVE
            } else {
                SpotifyPalette::TEXT
            };
            let feats_a = self.mix_stats(tr);
            let bpm_text = if feats_a.is_real {
                format!("{}", feats_a.bpm)
            } else {
                format!("~{}", feats_a.bpm)
            };

            let index_cell: Element<'_, Message> = if is_current && self.is_playing {
                container(self.animated_equalizer(14.0))
                    .width(Length::Fixed(34.0))
                    .into()
            } else if is_hovered {
                container(icons::icon(icons::PLAY_16, 13.0, SpotifyPalette::TEXT))
                    .width(Length::Fixed(34.0))
                    .into()
            } else {
                text(format!("{}", tr_idx + 1))
                    .size(14)
                    .color(title_color)
                    .width(Length::Fixed(34.0))
                    .into()
            };

            let row_btn = mouse_area(
                button(
                    row![
                        index_cell,
                        row![
                            self.cover_box(tr.cover_url.as_deref(), 40.0, 4.0),
                            column![
                                text(truncate(&tr.title, 40))
                                    .size(14)
                                    .font(FONT_UI_BOLD)
                                    .color(title_color),
                                text(truncate(&tr.artist, 40))
                                    .size(12)
                                    .color(SpotifyPalette::SUBTEXT),
                            ]
                            .spacing(2),
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center)
                        .width(Length::FillPortion(6)),
                        text(bpm_text)
                            .size(13)
                            .color(if feats_a.is_real {
                                SpotifyPalette::TEXT
                            } else {
                                SpotifyPalette::SUBTEXT
                            })
                            .width(Length::Fixed(64.0)),
                        container(
                            container(
                                text(feats_a.key_label(self.mix_standard_key))
                                    .size(11)
                                    .font(FONT_UI_BOLD)
                                    .color(SpotifyPalette::SIDEBAR),
                            )
                            .padding([2, 8])
                            .style(move |_| container::Style {
                                background: Some(Background::Color(feats_a.key_color)),
                                border: Border {
                                    radius: 4.0.into(),
                                    ..Default::default()
                                },
                                ..Default::default()
                            }),
                        )
                        .width(Length::Fixed(84.0)),
                        container(
                            text(format_duration(tr.duration_secs))
                                .size(13)
                                .color(SpotifyPalette::SUBTEXT)
                        )
                        .width(Length::Fixed(56.0))
                        .align_x(Alignment::End),
                    ]
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([6, 16])
                .style(move |_, _| {
                    let bg = if is_current {
                        SpotifyPalette::TINT_HOVER
                    } else if is_hovered {
                        SpotifyPalette::TINT_SUBTLE
                    } else {
                        Color::TRANSPARENT
                    };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        border: Border {
                            radius: 4.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                })
                .on_press(Message::PlayFromSource(make_source(tr_idx))),
            )
            .on_enter(Message::HoverTrack(Some(tr_idx)))
            .on_exit(Message::HoverTrack(None));

            rows = rows.push(row_btn);

            if let Some(next_tr) = tracks.get(tr_idx + 1) {
                let trans_key = format!("{collection_id}:{tr_idx}");
                let saved = self.mix_transitions.get(&trans_key);
                let is_editing_here = self.right_panel == RightPanel::MixEditor
                    && self
                        .editing_transition
                        .as_ref()
                        .is_some_and(|(c, i, _, _)| c == collection_id && *i == tr_idx);
                let customized = saved.is_some() || is_editing_here;
                let feats_b = self.mix_stats(next_tr);
                let (compat, compat_lbl) = harmonic_compatibility(&feats_a, &feats_b);
                let dot_col = match compat {
                    2 => SpotifyPalette::BUTTON_ACTIVE,
                    1 => Color::from_rgb(0.95, 0.72, 0.25),
                    _ => SpotifyPalette::SUBTEXT,
                };
                let label = if let Some(t) = saved {
                    let fx_tag = if t.fx_effect != "Нет" {
                        format!(" • {}", t.fx_effect)
                    } else if t.loop_mode != "Нет" {
                        format!(" • {}", t.loop_mode)
                    } else {
                        String::new()
                    };
                    format!("{} • {}т{fx_tag}", t.preset.label(), t.bars)
                } else {
                    format!("{} • {compat_lbl}", self.tr("Авто", "Auto"))
                };

                rows = rows.push(
                    container(
                        button(
                            row![
                                container(Space::new(6.0, 6.0)).style(move |_| container::Style {
                                    background: Some(Background::Color(dot_col)),
                                    border: Border {
                                        radius: 3.0.into(),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                }),
                                icons::icon(
                                    icons::MIX_16,
                                    12.0,
                                    if customized {
                                        SpotifyPalette::BUTTON_ACTIVE
                                    } else {
                                        SpotifyPalette::TEXT
                                    },
                                ),
                                text(label)
                                    .size(12)
                                    .font(FONT_UI_BOLD)
                                    .color(SpotifyPalette::TEXT),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        )
                        .padding([4, 12])
                        .style(move |_, status| button::Style {
                            background: Some(Background::Color(if is_editing_here {
                                Color::from_rgba(30.0 / 255.0, 215.0 / 255.0, 96.0 / 255.0, 0.18)
                            } else if matches!(status, button::Status::Hovered) {
                                SpotifyPalette::HIGHLIGHT_ELEVATED
                            } else {
                                SpotifyPalette::MAIN_ELEVATED
                            })),
                            border: Border {
                                radius: 14.0.into(),
                                width: if is_editing_here { 1.0 } else { 0.0 },
                                color: SpotifyPalette::BUTTON_ACTIVE,
                            },
                            ..Default::default()
                        })
                        .on_press(Message::OpenTransitionEditor(
                            collection_id.to_string(),
                            tr_idx,
                            tr.clone(),
                            next_tr.clone(),
                        )),
                    )
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 0.0,
                        bottom: 4.0,
                        left: 96.0,
                    }),
                );
            }
        }

        rows.into()
    }

    fn view_video(&self) -> Element<'_, Message> {
        let Some(tr) = &self.now_playing else {
            return container(
                text(self.tr(
                    "Выберите трек для просмотра видеоклипа",
                    "Select a track to watch its music video",
                ))
                    .size(18)
                    .font(FONT_TITLE_BOLD)
                    .color(SpotifyPalette::SUBTEXT),
            )
            .width(Length::Fill)
            .padding(48)
            .into();
        };

        let bg_top = self.animated_accent;
        let grad = Linear::new(Radians(PI))
            .add_stop(0.0, bg_top)
            .add_stop(1.0, SpotifyPalette::MAIN);

        let stage: Element<'_, Message> = if self.video_loading {
            container(
                column![
                    self.cover_box(tr.cover_url.as_deref(), 220.0, 12.0),
                    text(self.tr("Ищем видеоклип для трека...", "Finding music video..."))
                        .size(15)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::SUBTEXT),
                ]
                .spacing(16)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([36, 0])
            .align_x(Alignment::Center)
            .into()
        } else if let Some(frame) = &self.video_frame {
            container(
                image(frame.clone())
                    .width(Length::Fixed(720.0))
                    .height(Length::Fixed(405.0))
                    .filter_method(image::FilterMethod::Linear)
                    .content_fit(ContentFit::Contain),
            )
            .width(Length::Fill)
            .align_x(Alignment::Center)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::BLACK)),
                border: Border {
                    radius: 12.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .clip(true)
            .into()
        } else {
            let phase = self.anim_tick as f32 * 0.14;
            let mut wave_bars = row![].spacing(5.0).align_y(Alignment::Center);
            for i in 0..16 {
                let norm = ((phase + i as f32 * 0.55).sin() * 0.5 + 0.5).clamp(0.18, 1.0);
                let h = if self.is_playing { 14.0 + norm * 48.0 } else { 14.0 };
                wave_bars = wave_bars.push(
                    container(Space::new(6.0, h)).style(|_| container::Style {
                        background: Some(Background::Color(SpotifyPalette::BUTTON_ACTIVE)),
                        border: Border {
                            radius: 3.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                );
            }

            container(
                column![
                    self.cover_box(tr.cover_url.as_deref(), 240.0, 14.0),
                    container(wave_bars).height(Length::Fixed(68.0)).align_y(Alignment::Center),
                    text(self.tr(
                        "Прямой предпросмотр клипа в API не найден — доступна сцена и клип на YouTube",
                        "Direct stream unavailable — stage visualizer and YouTube search ready",
                    ))
                        .size(13)
                        .color(SpotifyPalette::SUBTEXT),
                ]
                .spacing(16)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([24, 0])
            .align_x(Alignment::Center)
            .into()
        };

        let ease = 1.0 - (1.0 - self.lyric_reveal_t.clamp(0.0, 1.0)).powi(3);
        let lyr_pos = self.lyric_pos();
        let sync_badge = if self.video_info.as_ref().and_then(|v| v.local_mp4.as_ref()).is_some() {
            if self.is_playing {
                format!(
                    "{} • {}",
                    self.tr("Синхр. с треком", "Synced"),
                    format_duration(self.position_secs as u32)
                )
            } else {
                format!(
                    "{} • {}",
                    self.tr("Пауза", "Paused"),
                    format_duration(self.position_secs as u32)
                )
            }
        } else {
            self.tr("Сцена трека", "Track stage").to_string()
        };

        let mut body = column![
            row![
                column![
                    text(format!("{} • {sync_badge}", self.tr("ВИДЕОКЛИП", "MUSIC VIDEO")))
                        .size(11)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::BUTTON_ACTIVE),
                    text(&tr.title)
                        .size(26)
                        .font(FONT_TITLE_EXTRABOLD)
                        .color(SpotifyPalette::TEXT),
                    text(&tr.artist)
                        .size(14)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::SUBTEXT),
                ]
                .spacing(4),
                Space::with_width(Length::Fill),
                button(
                    text(self.tr("Найти клип в YouTube", "Search on YouTube"))
                        .size(12)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::SIDEBAR),
                )
                .padding([8, 16])
                .style(|_, _| button::Style {
                    background: Some(Background::Color(SpotifyPalette::TEXT)),
                    border: Border {
                        radius: 18.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Message::OpenVideoExternal),
                button(
                    text(self.tr("Закрыть", "Close"))
                        .size(12)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::TEXT),
                )
                .padding([8, 14])
                .style(|_, _| button::Style {
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.3))),
                    border: Border {
                        radius: 18.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Message::ToggleVideo),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            stage,
        ]
        .spacing(18);

        if self.lyrics_loading {
            body = body.push(
                container(
                    text(self.tr("Загружаем синхронизированный текст...", "Loading synced lyrics..."))
                        .size(15)
                        .font(FONT_TITLE_BOLD)
                        .color(Color::from_rgba(1.0, 1.0, 1.0, 0.6)),
                )
                .width(Length::Fill)
                .align_x(Alignment::Center)
                .padding([8, 16]),
            );
        } else if let Some(lyr) = &self.lyrics {
            let active_idx = lyr.active_index(lyr_pos);
            let next_idx = active_idx
                .map(|i| i + 1)
                .or_else(|| lyr.scroll_index(lyr_pos).map(|i| i + 1))
                .or(Some(0));

            let mut lyr_col = column![].spacing(6).align_x(Alignment::Center);
            if let Some(aidx) = active_idx {
                if let Some(active_line) = lyr.lines.get(aidx) {
                    let spans = self.lyric_line_spans(lyr, aidx, active_line, lyr_pos);
                    let anim_size = 21.0 + 3.5 * ease;
                    lyr_col = lyr_col.push(
                        container(
                            rich_text::<Message, iced::Theme, iced::Renderer>(spans).size(anim_size),
                        )
                        .padding(iced::Padding {
                            top: (1.0 - ease) * 4.0 + 6.0,
                            right: 18.0,
                            bottom: ease * 2.0 + 6.0,
                            left: 18.0,
                        })
                        .style(move |_| container::Style {
                            background: Some(Background::Color(Color::from_rgba(
                                0.0,
                                0.0,
                                0.0,
                                0.36 + 0.14 * ease,
                            ))),
                            border: Border {
                                radius: 12.0.into(),
                                width: 1.0,
                                color: Color::from_rgba(1.0, 1.0, 1.0, 0.08 * ease),
                            },
                            ..Default::default()
                        }),
                    );
                }
            }
            if let Some(nidx) = next_idx {
                if let Some(next_line) = lyr.lines.get(nidx) {
                    lyr_col = lyr_col.push(
                        text(&next_line.text)
                            .size(14)
                            .font(FONT_TITLE_BOLD)
                            .color(Color::from_rgba(1.0, 1.0, 1.0, 0.48)),
                    );
                }
            }

            body = body.push(
                container(lyr_col)
                    .width(Length::Fill)
                    .align_x(Alignment::Center)
                    .padding([4, 16]),
            );
        }

        container(body)
            .width(Length::Fill)
            .padding([24, 32])
            .style(move |_| container::Style {
                background: Some(Background::Gradient(grad.into())),
                ..Default::default()
            })
            .into()
    }

    fn view_track_table<'a>(
        &'a self,
        tracks: &'a [Track],
        make_source: impl Fn(usize) -> TrackSource + 'a,
        is_current_fn: impl Fn(usize) -> bool + 'a,
        like_pl_idx: Option<usize>,
    ) -> Element<'a, Message> {
        let table_header = row![
            text("#")
                .size(12)
                .color(SpotifyPalette::SUBTEXT)
                .width(Length::Fixed(34.0)),
            text(self.tr("Название", "Title"))
                .size(12)
                .color(SpotifyPalette::SUBTEXT)
                .width(Length::FillPortion(5)),
            text(self.tr("Альбом", "Album"))
                .size(12)
                .color(SpotifyPalette::SUBTEXT)
                .width(Length::FillPortion(3)),
            Space::with_width(Length::Fixed(36.0)),
            container(icons::icon(icons::CLOCK_16, 15.0, SpotifyPalette::SUBTEXT))
                .width(Length::Fixed(56.0))
                .align_x(Alignment::End),
        ]
        .padding([6, 16])
        .align_y(Alignment::Center);

        let mut rows = column![
            table_header,
            container(horizontal_rule(1)).padding([0, 12]),
        ]
        .spacing(4);

        for (tr_idx, tr) in tracks.iter().enumerate() {
            let is_current = is_current_fn(tr_idx);
            let is_hovered = self.hovered_track_row == Some(tr_idx);
            let title_color = if is_current {
                SpotifyPalette::BUTTON_ACTIVE
            } else {
                SpotifyPalette::TEXT
            };

            let index_cell: Element<'_, Message> = if is_current && self.is_playing {
                container(self.animated_equalizer(14.0))
                    .width(Length::Fixed(34.0))
                    .into()
            } else if is_hovered {
                container(icons::icon(icons::PLAY_16, 13.0, SpotifyPalette::TEXT))
                    .width(Length::Fixed(34.0))
                    .into()
            } else {
                text(format!("{}", tr_idx + 1))
                    .size(14)
                    .color(title_color)
                    .width(Length::Fixed(34.0))
                    .into()
            };

            let like_cell: Element<'_, Message> = if let Some(pl_idx) = like_pl_idx {
                button(icons::icon(
                    if tr.liked {
                        icons::CHECK_CIRCLE_16
                    } else {
                        icons::PLUS_CIRCLE_16
                    },
                    16.0,
                    if tr.liked {
                        SpotifyPalette::BUTTON_ACTIVE
                    } else {
                        SpotifyPalette::SUBTEXT
                    },
                ))
                .padding(4)
                .style(|_, _| button::Style {
                    background: None,
                    ..Default::default()
                })
                .on_press(Message::ToggleLikeAt(pl_idx, tr_idx))
                .into()
            } else {
                Space::with_width(Length::Fixed(20.0)).into()
            };

            let row_btn = mouse_area(
                button(
                    row![
                        index_cell,
                        row![
                            self.cover_box(tr.cover_url.as_deref(), 40.0, 4.0),
                            column![
                                text(truncate(&tr.title, 40))
                                    .size(14)
                                    .font(FONT_UI_BOLD)
                                    .color(title_color),
                                text(truncate(&tr.artist, 40))
                                    .size(12)
                                    .color(SpotifyPalette::SUBTEXT),
                            ]
                            .spacing(2),
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center)
                        .width(Length::FillPortion(5)),
                        text(truncate(&tr.album, 32))
                            .size(13)
                            .color(SpotifyPalette::SUBTEXT)
                            .width(Length::FillPortion(3)),
                        container(like_cell).width(Length::Fixed(36.0)),
                        container(
                            text(format_duration(tr.duration_secs))
                                .size(13)
                                .color(SpotifyPalette::SUBTEXT)
                        )
                        .width(Length::Fixed(56.0))
                        .align_x(Alignment::End),
                    ]
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([6, 16])
                .style(move |_, _| {
                    let bg = if is_current {
                        SpotifyPalette::TINT_HOVER
                    } else if is_hovered {
                        SpotifyPalette::TINT_SUBTLE
                    } else {
                        Color::TRANSPARENT
                    };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        border: Border {
                            radius: 4.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                })
                .on_press(Message::PlayFromSource(make_source(tr_idx))),
            )
            .on_enter(Message::HoverTrack(Some(tr_idx)))
            .on_exit(Message::HoverTrack(None));

            rows = rows.push(row_btn);
        }

        rows.into()
    }

    fn view_playlist(&self, pl_idx: usize) -> Element<'_, Message> {
        let Some(pl) = self.playlists.get(pl_idx) else {
            return container(text("Playlist not found")).padding(24).into();
        };

        let header_grad = Linear::new(Radians(PI))
            .add_stop(0.0, pl.accent)
            .add_stop(1.0, SpotifyPalette::MAIN);

        let cover = self.playlist_cover(pl, 196.0, 6.0);

        let mix_on = self.mix_enabled.contains(&pl.id);
        let mut meta_col = column![
            text(if pl.id.starts_with("mix:") {
                self.tr("Персональный микс", "Made for you")
            } else {
                self.tr("Плейлист", "Playlist")
            })
            .size(13)
            .font(FONT_UI_BOLD)
            .color(SpotifyPalette::TEXT),
            text(truncate(&pl.name, 36))
                .size(46)
                .font(FONT_TITLE_EXTRABOLD)
                .color(SpotifyPalette::TEXT),
        ]
        .spacing(8);

        if !pl.description.trim().is_empty() {
            meta_col = meta_col.push(
                text(truncate(&pl.description, 110))
                    .size(13)
                    .font(FONT_UI)
                    .color(SpotifyPalette::SUBTEXT),
            );
        }

        meta_col = meta_col.push(
            text(if mix_on {
                format!(
                    "{} • {} • {} {}, {}",
                    pl.owner,
                    self.tr("Микс", "Mix"),
                    pl.tracks.len(),
                    self.tr("треков", "songs"),
                    format_total_duration(&pl.tracks)
                )
            } else {
                format!(
                    "{} • {} {}, {}",
                    pl.owner,
                    pl.tracks.len(),
                    self.tr("треков", "songs"),
                    format_total_duration(&pl.tracks)
                )
            })
            .size(13)
            .font(FONT_UI_BOLD)
            .color(SpotifyPalette::TEXT),
        );

        let hero = container(row![cover, meta_col].spacing(24).align_y(Alignment::End))
            .width(Length::Fill)
            .padding([28, 24])
            .style(move |_| container::Style {
                background: Some(Background::Gradient(header_grad.into())),
                ..Default::default()
            });

        let is_pl_playing = self.is_playing
            && matches!(
                self.active_source,
                Some(TrackSource::Playlist(p, _)) if p == pl_idx
            );

        let action_bar = container(
            row![
                green_circle_play(
                    56.0,
                    24.0,
                    is_pl_playing,
                    Message::PlayPlaylistFromTop(pl_idx),
                ),
                button(icons::icon(
                    icons::SHUFFLE_16,
                    22.0,
                    if self.shuffle {
                        SpotifyPalette::BUTTON_ACTIVE
                    } else {
                        SpotifyPalette::SUBTEXT
                    },
                ))
                .padding(8)
                .style(|_, _| button::Style {
                    background: None,
                    ..Default::default()
                })
                .on_press(Message::ToggleShuffle),
                self.view_mix_action_controls(&pl.id),
                icons::icon(icons::MORE_DOTS_16, 22.0, SpotifyPalette::SUBTEXT),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
        )
        .padding([16, 24]);

        let body: Element<'_, Message> = if pl.tracks.is_empty() {
            container(
                text(if self.auth_config.access_token.is_some() {
                    self.tr("Загружаем треки...", "Loading tracks...")
                } else {
                    self.tr("Войдите в Spotify для загрузки треков", "Sign in to Spotify to load tracks")
                })
                .size(14)
                .color(SpotifyPalette::SUBTEXT),
            )
            .padding(24)
            .into()
        } else {
            self.view_collection_table(
                &pl.id,
                &pl.tracks,
                move |tr_idx| TrackSource::Playlist(pl_idx, tr_idx),
                move |tr_idx| {
                    matches!(
                        self.active_source,
                        Some(TrackSource::Playlist(p, t)) if p == pl_idx && t == tr_idx
                    )
                },
                Some(pl_idx),
            )
        };

        column![
            hero,
            action_bar,
            container(body).padding(iced::Padding {
                top: 0.0,
                right: 12.0,
                bottom: 28.0,
                left: 12.0,
            })
        ]
        .into()
    }

    fn view_external_playlist<'a>(&'a self, id: &'a str) -> Element<'a, Message> {
        let Some(pl) = self.external_playlists.get(id) else {
            return container(text("Loading playlist...")).padding(24).into();
        };

        let header_grad = Linear::new(Radians(PI))
            .add_stop(0.0, pl.accent)
            .add_stop(1.0, SpotifyPalette::MAIN);

        let hero = container(
            row![
                self.playlist_cover(pl, 196.0, 6.0),
                column![
                    text("Playlist")
                        .size(13)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::TEXT),
                    text(truncate(&pl.name, 36))
                        .size(44)
                        .font(FONT_TITLE_EXTRABOLD)
                        .color(SpotifyPalette::TEXT),
                    text(format!(
                        "{} • {} {}",
                        pl.owner,
                        pl.tracks.len(),
                        self.tr("треков", "songs")
                    ))
                    .size(13)
                    .font(FONT_UI_BOLD)
                    .color(SpotifyPalette::TEXT),
                ]
                .spacing(8),
            ]
            .spacing(24)
            .align_y(Alignment::End),
        )
        .width(Length::Fill)
        .padding([28, 24])
        .style(move |_| container::Style {
            background: Some(Background::Gradient(header_grad.into())),
            ..Default::default()
        });

        let is_playing_here = self.is_playing
            && matches!(
                &self.active_source,
                Some(TrackSource::ExternalPlaylist(cur_id, _)) if cur_id == id
            );

        let action_bar = container(
            row![
                green_circle_play(
                    56.0,
                    24.0,
                    is_playing_here,
                    Message::PlayExternalPlaylistFromTop(id.to_string()),
                ),
                self.view_mix_action_controls(&pl.id),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
        )
        .padding([16, 24]);

        let id_owned = id.to_string();
        let body: Element<'_, Message> = if pl.tracks.is_empty() {
            container(
                text(self.tr(
                    "Загрузка треков с сервера Spotify... (или нажмите зелёную кнопку Play выше для запуска)",
                    "Loading tracks from Spotify server... (or press the green Play button above)",
                ))
                .size(14)
                .color(SpotifyPalette::SUBTEXT),
            )
            .padding(24)
            .into()
        } else {
            let id_for_cmp = id_owned.clone();
            self.view_collection_table(
                &pl.id,
                &pl.tracks,
                move |tr_idx| TrackSource::ExternalPlaylist(id_owned.clone(), tr_idx),
                move |tr_idx| {
                    matches!(
                        &self.active_source,
                        Some(TrackSource::ExternalPlaylist(cur_id, t)) if cur_id == &id_for_cmp && *t == tr_idx
                    )
                },
                None,
            )
        };

        column![
            hero,
            action_bar,
            container(body).padding(iced::Padding {
                top: 0.0,
                right: 12.0,
                bottom: 28.0,
                left: 12.0,
            })
        ]
        .into()
    }

    fn view_artist<'a>(&'a self, artist_id: &'a str) -> Element<'a, Message> {
        let Some((ar, albums, top_tracks)) = self.artist_details.get(artist_id) else {
            return container(text(self.tr("Загружаем исполнителя...", "Loading artist...")))
                .padding(24)
                .into();
        };

        let top_col = ar
            .image_url
            .as_ref()
            .and_then(|u| self.cover_accents.get(u).copied())
            .unwrap_or(Color::from_rgb(0.32, 0.14, 0.16));
        let banner_grad = Linear::new(Radians(PI))
            .add_stop(0.0, Color::from_rgba(0.05, 0.05, 0.07, 0.25))
            .add_stop(0.65, Color::from_rgba(top_col.r * 0.45, top_col.g * 0.45, top_col.b * 0.45, 0.72))
            .add_stop(1.0, SpotifyPalette::MAIN);

        let fol_txt = format_followers(ar.followers, self.is_en());
        let sub_line = match (fol_txt.is_empty(), ar.genres.is_empty()) {
            (false, false) => format!("{fol_txt} • {}", ar.genres.join(", ")),
            (false, true) => fol_txt,
            (true, false) => ar.genres.join(", "),
            (true, true) => format!("{} {}", albums.len(), self.tr("релизов в каталоге", "releases in catalog")),
        };

        let hero_fg = container(
            row![
                self.cover_box(ar.image_url.as_deref(), 156.0, 78.0),
                column![
                    row![
                        icons::icon(
                            icons::CHECK_CIRCLE_16,
                            16.0,
                            Color::from_rgb(0.24, 0.56, 0.98)
                        ),
                        text(self.tr("Подтверждено Spotify", "Verified Artist"))
                            .size(13)
                            .font(FONT_UI_BOLD)
                            .color(SpotifyPalette::TEXT),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    text(truncate(&ar.name, 30))
                        .size(52)
                        .font(FONT_TITLE_EXTRABOLD)
                        .color(SpotifyPalette::TEXT),
                    text(truncate(&sub_line, 80))
                        .size(14)
                        .color(Color::from_rgba(1.0, 1.0, 1.0, 0.85)),
                ]
                .spacing(8),
            ]
            .spacing(24)
            .align_y(Alignment::End),
        )
        .width(Length::Fill)
        .height(Length::Fixed(248.0))
        .align_y(Alignment::End)
        .padding([24, 28])
        .style(move |_| container::Style {
            background: Some(Background::Gradient(banner_grad.into())),
            ..Default::default()
        });

        let hero: Element<'a, Message> = if let Some(banner) = ar
            .image_url
            .as_deref()
            .and_then(|u| self.banner_covers.get(u))
        {
            stack![
                image(banner.clone())
                    .width(Length::Fill)
                    .height(Length::Fixed(248.0))
                    .filter_method(image::FilterMethod::Linear)
                    .content_fit(ContentFit::Cover),
                hero_fg,
            ]
            .width(Length::Fill)
            .height(Length::Fixed(248.0))
            .into()
        } else {
            let fallback_grad = Linear::new(Radians(PI))
                .add_stop(0.0, top_col)
                .add_stop(1.0, SpotifyPalette::MAIN);
            container(hero_fg)
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Gradient(fallback_grad.into())),
                    ..Default::default()
                })
                .into()
        };

        let is_artist_playing = self.is_playing
            && matches!(
                &self.active_source,
                Some(TrackSource::ArtistTop(cur_id, _)) if cur_id == artist_id
            );
        let is_followed = self.followed_artist_ids.contains(artist_id);
        let artist_cid = format!("artist:{artist_id}");
        let follow_label = if is_followed {
            self.tr("Подписка", "Following")
        } else {
            self.tr("Подписаться", "Follow")
        };

        let action_bar = container(
            row![
                green_circle_play(
                    56.0,
                    24.0,
                    is_artist_playing,
                    Message::PlayArtistFromTop(artist_id.to_string()),
                ),
                button(icons::icon(
                    icons::SHUFFLE_16,
                    22.0,
                    if self.shuffle {
                        SpotifyPalette::BUTTON_ACTIVE
                    } else {
                        SpotifyPalette::SUBTEXT
                    },
                ))
                .padding(8)
                .style(|_, _| button::Style {
                    background: None,
                    ..Default::default()
                })
                .on_press(Message::ToggleShuffle),
                button(
                    text(follow_label)
                        .size(13)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::TEXT),
                )
                .padding([7, 18])
                .style(move |_, status| button::Style {
                    background: Some(Background::Color(
                        if matches!(status, button::Status::Hovered) {
                            SpotifyPalette::TINT_SUBTLE
                        } else {
                            Color::TRANSPARENT
                        },
                    )),
                    border: Border {
                        radius: 18.0.into(),
                        width: 1.0,
                        color: if is_followed {
                            SpotifyPalette::BUTTON_ACTIVE
                        } else {
                            SpotifyPalette::SUBTEXT
                        },
                    },
                    ..Default::default()
                })
                .on_press(Message::ToggleFollowArtist(artist_id.to_string())),
                self.view_mix_action_controls(&artist_cid),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
        )
        .padding([12, 24]);

        let mut col = column![hero, action_bar].spacing(8);
        let aid_owned = artist_id.to_string();

        if !top_tracks.is_empty() {
            let aid_cmp = aid_owned.clone();
            col = col.push(
                container(
                    column![
                        text(self.tr("Популярные треки", "Popular tracks"))
                            .size(22)
                            .font(FONT_TITLE_BOLD)
                            .color(SpotifyPalette::TEXT),
                        self.view_collection_table(
                            &artist_cid,
                            top_tracks,
                            move |tr_idx| TrackSource::ArtistTop(aid_owned.clone(), tr_idx),
                            move |tr_idx| {
                                matches!(
                                    &self.active_source,
                                    Some(TrackSource::ArtistTop(cur, t)) if cur == &aid_cmp && *t == tr_idx
                                )
                            },
                            None,
                        ),
                    ]
                    .spacing(10),
                )
                .padding([0, 20]),
            );
        }

        if !albums.is_empty() {
            let cols_per_row = if self.right_panel == RightPanel::None { 5 } else { 4 };
            let mut discog_rows = column![].spacing(12);
            for chunk in albums.chunks(cols_per_row) {
                let mut al_row = row![].spacing(12);
                for al in chunk {
                    let al_id = al.id.clone();
                    al_row = al_row.push(
                        button(
                            column![
                                self.cover_box(al.image_url.as_deref(), 144.0, 6.0),
                                text(truncate(&al.name, 18))
                                    .size(14)
                                    .font(FONT_UI_BOLD)
                                    .color(SpotifyPalette::TEXT),
                                text(format!("{} • {}", al.release_year, self.tr("Альбом", "Album")))
                                    .size(12)
                                    .color(SpotifyPalette::SUBTEXT),
                            ]
                            .spacing(6),
                        )
                        .width(Length::Fill)
                        .padding(10)
                        .style(|_, status| button::Style {
                            background: Some(Background::Color(
                                if matches!(status, button::Status::Hovered) {
                                    SpotifyPalette::NAV_PILL
                                } else {
                                    Color::TRANSPARENT
                                },
                            )),
                            border: Border {
                                radius: 6.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        })
                        .on_press(Message::OpenAlbum(al_id)),
                    );
                }
                for _ in chunk.len()..cols_per_row {
                    al_row = al_row.push(Space::with_width(Length::Fill));
                }
                discog_rows = discog_rows.push(al_row);
            }
            col = col.push(
                container(
                    column![
                        text(self.tr("Дискография", "Discography"))
                            .size(22)
                            .font(FONT_TITLE_BOLD)
                            .color(SpotifyPalette::TEXT),
                        discog_rows,
                    ]
                    .spacing(12),
                )
                .padding([12, 24]),
            );
        }

        col.padding(iced::Padding {
            top: 0.0,
            right: 0.0,
            bottom: 28.0,
            left: 0.0,
        })
        .into()
    }

    fn view_album<'a>(&'a self, album_id: &'a str) -> Element<'a, Message> {
        let Some(al) = self.album_details.get(album_id) else {
            return container(text(self.tr("Загружаем альбом...", "Loading album...")))
                .padding(24)
                .into();
        };

        let top_col = al
            .image_url
            .as_ref()
            .and_then(|u| self.cover_accents.get(u).copied())
            .unwrap_or(al.accent);
        let header_grad = Linear::new(Radians(PI))
            .add_stop(0.0, top_col)
            .add_stop(1.0, SpotifyPalette::MAIN);

        let artist_id_opt = al.tracks.first().and_then(|t| t.artist_id.clone());
        let artist_link: Element<'_, Message> = if let Some(aid) = artist_id_opt {
            button(
                text(format!(
                    "{} • {} • {} {}, {}",
                    al.artist,
                    al.release_year,
                    al.tracks.len(),
                    self.tr("треков", "songs"),
                    format_total_duration(&al.tracks)
                ))
                .size(13)
                .font(FONT_UI_BOLD)
                .color(SpotifyPalette::TEXT),
            )
            .padding(0)
            .style(|_, _| button::Style {
                background: None,
                ..Default::default()
            })
            .on_press(Message::OpenArtist(aid))
            .into()
        } else {
            text(format!(
                "{} • {} • {} {}, {}",
                al.artist,
                al.release_year,
                al.tracks.len(),
                self.tr("треков", "songs"),
                format_total_duration(&al.tracks)
            ))
            .size(13)
            .font(FONT_UI_BOLD)
            .color(SpotifyPalette::TEXT)
            .into()
        };

        let hero = container(
            row![
                {
                    let cover = self.cover_box(al.image_url.as_deref(), 196.0, 6.0);
                    if let Some(u) = al.image_url.as_ref().filter(|s| !s.is_empty()) {
                        button(cover)
                            .padding(0)
                            .style(|_, _| button::Style {
                                background: None,
                                ..Default::default()
                            })
                            .on_press(Message::OpenCoverLightbox(
                                u.clone(),
                                al.name.clone(),
                                al.artist.clone(),
                            ))
                            .into()
                    } else {
                        cover
                    }
                },
                column![
                    text(self.tr("Альбом", "Album"))
                        .size(13)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::TEXT),
                    text(truncate(&al.name, 34))
                        .size(44)
                        .font(FONT_TITLE_EXTRABOLD)
                        .color(SpotifyPalette::TEXT),
                    artist_link,
                ]
                .spacing(8),
            ]
            .spacing(24)
            .align_y(Alignment::End),
        )
        .width(Length::Fill)
        .padding([28, 24])
        .style(move |_| container::Style {
            background: Some(Background::Gradient(header_grad.into())),
            ..Default::default()
        });

        let is_playing_here = self.is_playing
            && matches!(
                &self.active_source,
                Some(TrackSource::Album(cur_id, _)) if cur_id == album_id
            );

        let album_cid = format!("album:{album_id}");
        let action_bar = container(
            row![
                green_circle_play(
                    56.0,
                    24.0,
                    is_playing_here,
                    Message::PlayAlbumFromTop(album_id.to_string()),
                ),
                button(icons::icon(
                    icons::SHUFFLE_16,
                    22.0,
                    if self.shuffle {
                        SpotifyPalette::BUTTON_ACTIVE
                    } else {
                        SpotifyPalette::SUBTEXT
                    },
                ))
                .padding(8)
                .style(|_, _| button::Style {
                    background: None,
                    ..Default::default()
                })
                .on_press(Message::ToggleShuffle),
                self.view_mix_action_controls(&album_cid),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
        )
        .padding([16, 24]);

        let aid_owned = album_id.to_string();
        let aid_cmp = aid_owned.clone();
        let table = self.view_collection_table(
            &album_cid,
            &al.tracks,
            move |tr_idx| TrackSource::Album(aid_owned.clone(), tr_idx),
            move |tr_idx| {
                matches!(
                    &self.active_source,
                    Some(TrackSource::Album(cur, t)) if cur == &aid_cmp && *t == tr_idx
                )
            },
            None,
        );

        column![
            hero,
            action_bar,
            container(table).padding(iced::Padding {
                top: 0.0,
                right: 12.0,
                bottom: 28.0,
                left: 12.0,
            })
        ]
        .into()
    }

    fn view_search(&self) -> Element<'_, Message> {
        let q = self.search_query.trim().to_lowercase();
        if q.is_empty() {
            let cats = browse_categories();
            let mut grid = column![text("Browse all")
                .size(22)
                .font(FONT_TITLE_BOLD)
                .color(SpotifyPalette::TEXT)]
            .spacing(16);

            for chunk in cats.chunks(4) {
                let mut r = row![].spacing(14);
                for (name, color) in chunk {
                    let c = *color;
                    let tile = button(
                        container(
                            text(*name)
                                .size(18)
                                .font(FONT_TITLE_BOLD)
                                .color(SpotifyPalette::TEXT),
                        )
                        .padding(16),
                    )
                    .width(Length::Fill)
                    .height(Length::Fixed(112.0))
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(c)),
                        border: Border {
                            radius: 8.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .on_press(Message::OpenCategory((*name).to_string()));
                    r = r.push(tile);
                }
                grid = grid.push(r);
            }
            return container(grid).padding(24).into();
        }

        let card_count = if self.right_panel == RightPanel::None { 5 } else { 4 };
        let mut content = column![].spacing(24);

        if self.is_searching {
            content = content.push(
                text(self.tr("Ищем в Spotify...", "Searching Spotify..."))
                    .size(13)
                    .color(SpotifyPalette::BUTTON_ACTIVE),
            );
        }

        if let Some(err) = &self.search_error {
            content = content.push(
                container(text(err).size(13).color(Color::from_rgb(1.0, 0.58, 0.6)))
                    .padding(10)
                    .style(|_| container::Style {
                        background: Some(Background::Color(Color::from_rgba(0.9, 0.15, 0.2, 0.15))),
                        border: Border {
                            radius: 6.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
            );
        }

        if !self.search_result.tracks.is_empty() {
            let top = &self.search_result.tracks[0];
            let top_card = button(
                column![
                    self.cover_box(top.cover_url.as_deref(), 92.0, 6.0),
                    text(truncate(&top.title, 26))
                        .size(26)
                        .font(FONT_TITLE_EXTRABOLD)
                        .color(SpotifyPalette::TEXT),
                    row![
                        text(self.tr("Трек", "Song")).size(12).color(SpotifyPalette::SUBTEXT),
                        text("•").size(12).color(SpotifyPalette::SUBTEXT),
                        text(truncate(&top.artist, 28))
                            .size(13)
                            .font(FONT_UI_BOLD)
                            .color(SpotifyPalette::TEXT),
                    ]
                    .spacing(6),
                    green_circle_play(44.0, 18.0, false, Message::PlayFromSource(TrackSource::Search(0))),
                ]
                .spacing(12),
            )
            .width(Length::Fill)
            .padding(20)
            .style(|_, status| button::Style {
                background: Some(Background::Color(
                    if matches!(status, button::Status::Hovered) {
                        SpotifyPalette::CARD
                    } else {
                        SpotifyPalette::HIGHLIGHT
                    },
                )),
                border: Border {
                    radius: 8.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_press(Message::PlayFromSource(TrackSource::Search(0)));

            let mut songs_col = column![].spacing(4);
            for (idx, tr) in self.search_result.tracks.iter().take(4).enumerate() {
                let is_cur = matches!(self.active_source, Some(TrackSource::Search(i)) if i == idx);
                let item = button(
                    row![
                        self.cover_box(tr.cover_url.as_deref(), 40.0, 4.0),
                        column![
                            text(truncate(&tr.title, 34))
                                .size(14)
                                .font(FONT_UI_BOLD)
                                .color(if is_cur {
                                    SpotifyPalette::BUTTON_ACTIVE
                                } else {
                                    SpotifyPalette::TEXT
                                }),
                            text(truncate(&tr.artist, 34))
                                .size(12)
                                .color(SpotifyPalette::SUBTEXT),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        text(format_duration(tr.duration_secs))
                            .size(12)
                            .color(SpotifyPalette::SUBTEXT),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([6, 10])
                .style(|_, status| button::Style {
                    background: Some(Background::Color(
                        if matches!(status, button::Status::Hovered) {
                            SpotifyPalette::TINT_SUBTLE
                        } else {
                            Color::TRANSPARENT
                        },
                    )),
                    border: Border {
                        radius: 4.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Message::PlayFromSource(TrackSource::Search(idx)));
                songs_col = songs_col.push(item);
            }

            content = content.push(
                row![
                    column![
                        text(self.tr("Лучший результат", "Top result"))
                            .size(20)
                            .font(FONT_TITLE_BOLD)
                            .color(SpotifyPalette::TEXT),
                        top_card,
                    ]
                    .spacing(12)
                    .width(Length::FillPortion(2)),
                    column![
                        text(self.tr("Треки", "Songs"))
                            .size(20)
                            .font(FONT_TITLE_BOLD)
                            .color(SpotifyPalette::TEXT),
                        songs_col,
                    ]
                    .spacing(12)
                    .width(Length::FillPortion(3)),
                ]
                .spacing(20),
            );
        }

        if !self.search_result.artists.is_empty() {
            let mut ar_row = row![].spacing(12);
            for ar in self.search_result.artists.iter().take(card_count) {
                let aid = ar.id.clone();
                ar_row = ar_row.push(
                    button(
                        column![
                            self.cover_box(ar.image_url.as_deref(), 136.0, 68.0),
                            text(truncate(&ar.name, 18))
                                .size(14)
                                .font(FONT_UI_BOLD)
                                .color(SpotifyPalette::TEXT),
                            text(self.tr("Исполнитель", "Artist")).size(12).color(SpotifyPalette::SUBTEXT),
                        ]
                        .spacing(6),
                    )
                    .width(Length::Fill)
                    .padding(10)
                    .style(|_, status| button::Style {
                        background: Some(Background::Color(
                            if matches!(status, button::Status::Hovered) {
                                SpotifyPalette::NAV_PILL
                            } else {
                                Color::TRANSPARENT
                            },
                        )),
                        border: Border {
                            radius: 6.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .on_press(Message::OpenArtist(aid)),
                );
            }
            content = content.push(
                column![
                    text(self.tr("Исполнители", "Artists"))
                        .size(20)
                        .font(FONT_TITLE_BOLD)
                        .color(SpotifyPalette::TEXT),
                    ar_row,
                ]
                .spacing(12),
            );
        }

        if !self.search_result.albums.is_empty() {
            let mut al_row = row![].spacing(12);
            for al in self.search_result.albums.iter().take(card_count) {
                let al_id = al.id.clone();
                al_row = al_row.push(
                    button(
                        column![
                            self.cover_box(al.image_url.as_deref(), 136.0, 6.0),
                            text(truncate(&al.name, 18))
                                .size(14)
                                .font(FONT_UI_BOLD)
                                .color(SpotifyPalette::TEXT),
                            text(truncate(&format!("{} • {}", al.release_year, al.artist), 22))
                                .size(12)
                                .color(SpotifyPalette::SUBTEXT),
                        ]
                        .spacing(6),
                    )
                    .width(Length::Fill)
                    .padding(10)
                    .style(|_, status| button::Style {
                        background: Some(Background::Color(
                            if matches!(status, button::Status::Hovered) {
                                SpotifyPalette::NAV_PILL
                            } else {
                                Color::TRANSPARENT
                            },
                        )),
                        border: Border {
                            radius: 6.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .on_press(Message::OpenAlbum(al_id)),
                );
            }
            content = content.push(
                column![
                    text(self.tr("Альбомы", "Albums"))
                        .size(20)
                        .font(FONT_TITLE_BOLD)
                        .color(SpotifyPalette::TEXT),
                    al_row,
                ]
                .spacing(12),
            );
        }

        if !self.search_result.playlists.is_empty() {
            let mut pl_row = row![].spacing(12);
            for pl in self.search_result.playlists.iter().take(card_count) {
                let pl_clone = pl.clone();
                pl_row = pl_row.push(
                    button(
                        column![
                            self.playlist_cover(pl, 136.0, 6.0),
                            text(truncate(&pl.name, 18))
                                .size(14)
                                .font(FONT_UI_BOLD)
                                .color(SpotifyPalette::TEXT),
                            text(truncate(&format!("{} {}", self.tr("От", "By"), pl.owner), 22))
                                .size(12)
                                .color(SpotifyPalette::SUBTEXT),
                        ]
                        .spacing(6),
                    )
                    .width(Length::Fill)
                    .padding(10)
                    .style(|_, status| button::Style {
                        background: Some(Background::Color(
                            if matches!(status, button::Status::Hovered) {
                                SpotifyPalette::NAV_PILL
                            } else {
                                Color::TRANSPARENT
                            },
                        )),
                        border: Border {
                            radius: 6.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .on_press(Message::OpenExternalPlaylist(pl_clone)),
                );
            }
            content = content.push(
                column![
                    text(self.tr("Плейлисты", "Playlists"))
                        .size(20)
                        .font(FONT_TITLE_BOLD)
                        .color(SpotifyPalette::TEXT),
                    pl_row,
                ]
                .spacing(12),
            );
        }

        if self.search_result.tracks.is_empty() && !self.is_searching {
            let mut list = column![text(if self.is_en() {
                format!("Library results for \"{}\"", self.search_query)
            } else {
                format!("Результаты в медиатеке для «{}»", self.search_query)
            })
                .size(20)
                .font(FONT_TITLE_BOLD)
                .color(SpotifyPalette::TEXT)]
            .spacing(8);

            for (pl_idx, pl) in self.playlists.iter().enumerate() {
                for (tr_idx, tr) in pl.tracks.iter().enumerate() {
                    if tr.title.to_lowercase().contains(&q)
                        || tr.artist.to_lowercase().contains(&q)
                        || tr.album.to_lowercase().contains(&q)
                    {
                        list = list.push(
                            button(
                                row![
                                    self.cover_box(tr.cover_url.as_deref(), 40.0, 4.0),
                                    column![
                                        text(&tr.title)
                                            .size(14)
                                            .font(FONT_UI_BOLD)
                                            .color(SpotifyPalette::TEXT),
                                        text(format!("{} • {}", tr.artist, tr.album))
                                            .size(12)
                                            .color(SpotifyPalette::SUBTEXT),
                                    ]
                                    .spacing(2)
                                    .width(Length::Fill),
                                    text(format_duration(tr.duration_secs))
                                        .size(12)
                                        .color(SpotifyPalette::SUBTEXT),
                                ]
                                .spacing(12)
                                .align_y(Alignment::Center),
                            )
                            .width(Length::Fill)
                            .padding([6, 10])
                            .style(|_, status| button::Style {
                                background: Some(Background::Color(
                                    if matches!(status, button::Status::Hovered) {
                                        SpotifyPalette::TINT_SUBTLE
                                    } else {
                                        Color::TRANSPARENT
                                    },
                                )),
                                border: Border {
                                    radius: 4.0.into(),
                                    ..Default::default()
                                },
                                ..Default::default()
                            })
                            .on_press(Message::PlayFromSource(TrackSource::Playlist(
                                pl_idx, tr_idx,
                            ))),
                        );
                    }
                }
            }
            content = content.push(list);
        }

        container(content).padding(24).into()
    }

    // --- 4. RIGHT PANEL (Now Playing View / Queue) ---
    fn view_now_playing_panel(&self) -> Element<'_, Message> {
        let context_name = self
            .active_track_list()
            .map(|(n, _, _)| n)
            .unwrap_or("Now Playing");

        let header = row![
            text(truncate(context_name, 22))
                .size(15)
                .font(FONT_UI_BOLD)
                .color(SpotifyPalette::TEXT),
            Space::with_width(Length::Fill),
            button(icons::icon(icons::CLOSE_16, 14.0, SpotifyPalette::SUBTEXT))
                .padding(6)
                .style(|_, _| button::Style {
                    background: None,
                    ..Default::default()
                })
                .on_press(Message::SetRightPanel(RightPanel::None)),
        ]
        .align_y(Alignment::Center);

        let body: Element<'_, Message> = if let Some(tr) = &self.now_playing {
            let art_box = self.cover_box(tr.cover_url.as_deref(), 264.0, 8.0);
            let glow_pulse = if self.is_playing {
                0.22 + 0.12 * (self.anim_tick as f32 * 0.075).sin()
            } else {
                0.10
            };
            let glow_accent = self.animated_accent;
            let art_clickable: Element<'_, Message> =
                if let Some(u) = tr.cover_url.as_ref().filter(|s| !s.is_empty()) {
                    button(art_box)
                        .padding(0)
                        .style(|_, _| button::Style {
                            background: None,
                            ..Default::default()
                        })
                        .on_press(Message::OpenCoverLightbox(
                            u.clone(),
                            tr.album.clone(),
                            tr.artist.clone(),
                        ))
                        .into()
                } else {
                    art_box
                };
            let art: Element<'_, Message> = container(art_clickable)
                .padding(3)
                .style(move |_| container::Style {
                    border: Border {
                        radius: 10.0.into(),
                        width: 1.5,
                        color: Color::from_rgba(
                            glow_accent.r,
                            glow_accent.g,
                            glow_accent.b,
                            glow_pulse,
                        ),
                    },
                    ..Default::default()
                })
                .into();
            let artist_btn: Element<'_, Message> = if let Some(aid) = tr.artist_id.clone() {
                button(
                    text(truncate(&tr.artist, 28))
                        .size(14)
                        .color(SpotifyPalette::SUBTEXT),
                )
                .padding(0)
                .style(|_, _| button::Style {
                    background: None,
                    ..Default::default()
                })
                .on_press(Message::OpenArtist(aid))
                .into()
            } else {
                text(truncate(&tr.artist, 28))
                    .size(14)
                    .color(SpotifyPalette::SUBTEXT)
                    .into()
            };

            let meta = row![
                column![
                    text(truncate(&tr.title, 22))
                        .size(20)
                        .font(FONT_TITLE_BOLD)
                        .color(SpotifyPalette::TEXT),
                    artist_btn,
                ]
                .spacing(4)
                .width(Length::Fill),
                button(icons::icon(
                    if tr.liked {
                        icons::CHECK_CIRCLE_16
                    } else {
                        icons::PLUS_CIRCLE_16
                    },
                    18.0,
                    if tr.liked {
                        SpotifyPalette::BUTTON_ACTIVE
                    } else {
                        SpotifyPalette::SUBTEXT
                    },
                ))
                .padding(4)
                .style(|_, _| button::Style {
                    background: None,
                    ..Default::default()
                })
                .on_press(Message::ToggleLikeCurrent),
            ]
            .align_y(Alignment::Center);

            let preview_line = if self.lyrics_loading {
                self.tr("Загрузка текста...", "Loading lyrics...").to_string()
            } else if let Some(lyr) = &self.lyrics {
                let idx = lyr.active_index(self.lyric_pos()).unwrap_or(0);
                lyr.lines
                    .get(idx)
                    .map(|l| l.text.clone())
                    .unwrap_or_else(|| self.tr("Нажми «Развернуть» для просмотра", "Press Expand to view lyrics").into())
            } else {
                self.tr("Текст пока недоступен", "Lyrics unavailable yet").into()
            };

            let lyrics_card = container(
                column![
                    text(self.tr("Предпросмотр текста", "Lyrics preview"))
                        .size(13)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::TEXT),
                    text(truncate(&preview_line, 68))
                        .size(16)
                        .font(FONT_TITLE_BOLD)
                        .color(SpotifyPalette::TEXT),
                    row![
                        button(
                            text(self.tr("Видеоклип", "Music video"))
                                .size(12)
                                .font(FONT_UI_BOLD)
                                .color(SpotifyPalette::TEXT),
                        )
                        .padding([6, 12])
                        .style(|_, status| button::Style {
                            background: Some(Background::Color(
                                if matches!(status, button::Status::Hovered) {
                                    SpotifyPalette::TINT_ACTIVE
                                } else {
                                    SpotifyPalette::TINT_SUBTLE
                                },
                            )),
                            border: Border {
                                radius: 16.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        })
                        .on_press(Message::ToggleVideo),
                        Space::with_width(Length::Fill),
                        button(
                            text(self.tr("Развернуть", "Expand"))
                                .size(12)
                                .font(FONT_UI_BOLD)
                                .color(SpotifyPalette::SIDEBAR),
                        )
                        .padding([6, 14])
                        .style(|_, status| button::Style {
                            background: Some(Background::Color(
                                if matches!(status, button::Status::Hovered) {
                                    Color::from_rgb(0.92, 0.92, 0.92)
                                } else {
                                    SpotifyPalette::TEXT
                                },
                            )),
                            border: Border {
                                radius: 16.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        })
                        .on_press(Message::ToggleLyrics),
                    ],
                ]
                .spacing(10),
            )
            .width(Length::Fill)
            .padding(14)
            .style(|_| container::Style {
                background: Some(Background::Color(SpotifyPalette::HIGHLIGHT_ELEVATED)),
                border: Border {
                    radius: 8.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            });

            let credits_header = if let Some(aid) = tr.artist_id.clone() {
                row![
                    text(self.tr("Сведения", "Credits"))
                        .size(13)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::TEXT),
                    Space::with_width(Length::Fill),
                    button(
                        text(self.tr("Показать все", "Show all"))
                            .size(12)
                            .font(FONT_UI_BOLD)
                            .color(SpotifyPalette::SUBTEXT),
                    )
                    .padding(0)
                    .style(|_, _| button::Style {
                        background: None,
                        ..Default::default()
                    })
                    .on_press(Message::OpenArtist(aid)),
                ]
                .align_y(Alignment::Center)
            } else {
                row![text(self.tr("Сведения", "Credits"))
                    .size(13)
                    .font(FONT_UI_BOLD)
                    .color(SpotifyPalette::TEXT)]
            };

            let album_card = container(
                column![
                    credits_header,
                    column![
                        text(truncate(&tr.artist, 28))
                            .size(14)
                            .font(FONT_UI_BOLD)
                            .color(SpotifyPalette::TEXT),
                        text(self.tr("Основной исполнитель", "Main Artist"))
                            .size(12)
                            .color(SpotifyPalette::SUBTEXT),
                    ]
                    .spacing(2),
                    text(format!("{}: {}", self.tr("Альбом", "Album"), tr.album))
                        .size(12)
                        .color(SpotifyPalette::SUBTEXT),
                ]
                .spacing(8),
            )
            .width(Length::Fill)
            .padding(14)
            .style(|_| container::Style {
                background: Some(Background::Color(SpotifyPalette::NAV_PILL)),
                border: Border {
                    radius: 8.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            });

            column![art, meta, lyrics_card, album_card].spacing(14).into()
        } else {
            text(self.tr("Выберите трек для воспроизведения", "Select a track to play"))
                .size(14)
                .color(SpotifyPalette::SUBTEXT)
                .into()
        };

        container(
            column![
                header,
                scrollable(body)
                    .height(Length::Fill)
                    .style(spotify_scrollbar_style),
            ]
            .spacing(16)
            .padding(16),
        )
        .width(Length::Fixed(Layout::RIGHT_PANEL_WIDTH))
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(SpotifyPalette::MAIN)),
            border: Border {
                radius: Layout::PANEL_RADIUS.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
    }

    fn view_queue_panel(&self) -> Element<'_, Message> {
        let header = row![
            text("Queue")
                .size(15)
                .font(FONT_UI_BOLD)
                .color(SpotifyPalette::TEXT),
            Space::with_width(Length::Fill),
            button(icons::icon(icons::CLOSE_16, 14.0, SpotifyPalette::SUBTEXT))
                .padding(6)
                .style(|_, _| button::Style {
                    background: None,
                    ..Default::default()
                })
                .on_press(Message::SetRightPanel(RightPanel::None)),
        ]
        .align_y(Alignment::Center);

        let mut items = column![].spacing(4);
        if let Some((_, list, cur_idx)) = self.active_track_list() {
            items = items.push(
                text("Next up")
                    .size(13)
                    .font(FONT_UI_BOLD)
                    .color(SpotifyPalette::SUBTEXT),
            );
            for (idx, tr) in list.iter().enumerate() {
                let active = idx == cur_idx;
                let color = if active {
                    SpotifyPalette::BUTTON_ACTIVE
                } else {
                    SpotifyPalette::TEXT
                };
                let next_src = match self.active_source.clone() {
                    Some(TrackSource::Playlist(p, _)) => TrackSource::Playlist(p, idx),
                    Some(TrackSource::Mix(m, _)) => TrackSource::Mix(m, idx),
                    Some(TrackSource::ExternalPlaylist(id, _)) => TrackSource::ExternalPlaylist(id, idx),
                    Some(TrackSource::Album(id, _)) => TrackSource::Album(id, idx),
                    Some(TrackSource::ArtistTop(id, _)) => TrackSource::ArtistTop(id, idx),
                    Some(TrackSource::Recent(_)) => TrackSource::Recent(idx),
                    _ => TrackSource::Search(idx),
                };
                items = items.push(
                    button(
                        row![
                            self.cover_box(tr.cover_url.as_deref(), 40.0, 4.0),
                            column![
                                text(truncate(&tr.title, 22))
                                    .size(13)
                                    .font(FONT_UI_BOLD)
                                    .color(color),
                                text(truncate(&tr.artist, 24))
                                    .size(11)
                                    .color(SpotifyPalette::SUBTEXT),
                            ]
                            .spacing(2),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([6, 6])
                    .style(|_, status| button::Style {
                        background: Some(Background::Color(
                            if matches!(status, button::Status::Hovered) {
                                SpotifyPalette::TINT_SUBTLE
                            } else {
                                Color::TRANSPARENT
                            },
                        )),
                        border: Border {
                            radius: 4.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .on_press(Message::PlayFromSource(next_src)),
                );
            }
        }

        container(
            column![
                header,
                scrollable(items)
                    .height(Length::Fill)
                    .style(spotify_scrollbar_style),
            ]
            .spacing(14)
            .padding(16),
        )
        .width(Length::Fixed(Layout::RIGHT_PANEL_WIDTH))
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(SpotifyPalette::MAIN)),
            border: Border {
                radius: Layout::PANEL_RADIUS.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
    }

    fn view_mix_editor_panel(&self) -> Element<'_, Message> {
        let header = row![
            text(self.tr("Редактор перехода", "Edit transition"))
                .size(15)
                .font(FONT_UI_BOLD)
                .color(SpotifyPalette::TEXT),
            Space::with_width(Length::Fill),
            button(
                text(self.tr("Сохранить", "Save"))
                    .size(12)
                    .font(FONT_UI_BOLD)
                    .color(SpotifyPalette::SIDEBAR),
            )
            .padding([5, 14])
            .style(|_, status| button::Style {
                background: Some(Background::Color(
                    if matches!(status, button::Status::Hovered) {
                        Color::from_rgb(59.0 / 255.0, 228.0 / 255.0, 119.0 / 255.0)
                    } else {
                        SpotifyPalette::BUTTON_ACTIVE
                    },
                )),
                border: Border {
                    radius: 16.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_press(Message::SaveTransition),
            button(icons::icon(icons::CLOSE_16, 14.0, SpotifyPalette::SUBTEXT))
                .padding(6)
                .style(|_, _| button::Style {
                    background: None,
                    ..Default::default()
                })
                .on_press(Message::SetRightPanel(RightPanel::None)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let body: Element<'_, Message> = if let Some((cid, tr_idx, tr_a, tr_b)) = &self.editing_transition {
            let fa = self.mix_stats(tr_a);
            let fb = self.mix_stats(tr_b);
            let (bpm_a, key_a, col_a) = (fa.bpm, fa.key_label(self.mix_standard_key), fa.key_color);
            let (bpm_b, key_b, col_b) = (fb.bpm, fb.key_label(self.mix_standard_key), fb.key_color);
            let (compat, compat_lbl) = harmonic_compatibility(&fa, &fb);
            let compat_col = match compat {
                2 => SpotifyPalette::BUTTON_ACTIVE,
                1 => Color::from_rgb(0.95, 0.72, 0.25),
                _ => SpotifyPalette::SUBTEXT,
            };
            let play_u = self
                .mix_active_progress
                .as_ref()
                .filter(|(c, i, _)| c == cid && *i == *tr_idx)
                .map(|(_, _, u)| *u);
            let seed_a = tr_a.title.bytes().fold(17u64, |acc, b| acc.wrapping_add(b as u64 * 13));
            let seed_b = tr_b.title.bytes().fold(31u64, |acc, b| acc.wrapping_add(b as u64 * 19));

            let track_row = |tr: &Track, bpm: u16, key: String, col: Color| {
                row![
                    self.cover_box(tr.cover_url.as_deref(), 32.0, 4.0),
                    column![
                        text(truncate(&tr.title, 18))
                            .size(13)
                            .font(FONT_UI_BOLD)
                            .color(SpotifyPalette::TEXT),
                        text(truncate(&tr.artist, 20))
                            .size(11)
                            .color(SpotifyPalette::SUBTEXT),
                    ]
                    .spacing(1)
                    .width(Length::Fill),
                    text(format!("{bpm} BPM"))
                        .size(11)
                        .color(SpotifyPalette::SUBTEXT),
                    container(
                        text(key)
                            .size(11)
                            .font(FONT_UI_BOLD)
                            .color(SpotifyPalette::SIDEBAR),
                    )
                    .padding([2, 6])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(col)),
                        border: Border {
                            radius: 4.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
            };

            let wave = Canvas::new(TransitionWaveCanvas {
                bars: self.draft_transition.bars,
                volume_curve: self.draft_transition.volume_curve.clone(),
                fx_effect: self.draft_transition.fx_effect.clone(),
                filter_mode: self.draft_transition.filter_mode.clone(),
                track_a_seed: seed_a,
                track_b_seed: seed_b,
                play_u,
            })
            .width(Length::Fill)
            .height(Length::Fixed(164.0));

            let wave_box = container(
                column![
                    wave,
                    row![
                        button(
                            row![
                                icons::icon(icons::PLAY_16, 11.0, SpotifyPalette::TEXT),
                                text(self.tr("Прослушать", "Preview"))
                                    .size(11)
                                    .font(FONT_UI_BOLD)
                                    .color(SpotifyPalette::TEXT),
                            ]
                            .spacing(5)
                            .align_y(Alignment::Center),
                        )
                        .padding([5, 10])
                        .style(|_, _| button::Style {
                            background: Some(Background::Color(SpotifyPalette::NAV_PILL)),
                            border: Border {
                                radius: 12.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        })
                        .on_press(Message::PreviewTransition),
                        Space::with_width(Length::Fill),
                        button(
                            text(format!("{} {}", self.draft_transition.bars, self.tr("такта", "bars")))
                                .size(11)
                                .font(FONT_UI_BOLD)
                                .color(SpotifyPalette::TEXT),
                        )
                        .padding([5, 12])
                        .style(|_, _| button::Style {
                            background: Some(Background::Color(SpotifyPalette::HIGHLIGHT_ELEVATED)),
                            border: Border {
                                radius: 12.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        })
                        .on_press(Message::CycleTransitionBars),
                    ]
                    .padding([8, 10])
                    .align_y(Alignment::Center),
                ],
            )
            .width(Length::Fill)
            .clip(true)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgb(0.09, 0.09, 0.11))),
                border: Border {
                    radius: 8.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            });

            let preset_btn = |preset: MixPreset| {
                let active = self.draft_transition.preset == preset;
                button(
                    text(preset.label())
                        .size(12)
                        .font(FONT_UI_BOLD)
                        .color(if active {
                            SpotifyPalette::SIDEBAR
                        } else {
                            SpotifyPalette::TEXT
                        }),
                )
                .padding([6, 12])
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(if active {
                        SpotifyPalette::TEXT
                    } else {
                        SpotifyPalette::NAV_PILL
                    })),
                    border: Border {
                        radius: 16.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Message::SetTransitionPreset(preset))
            };

            let param_row = |label: &'static str, val: String, bar_col: Color, msg: Message| {
                button(
                    row![
                        container(Space::new(3.0, 16.0)).style(move |_| container::Style {
                            background: Some(Background::Color(bar_col)),
                            border: Border {
                                radius: 1.5.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                        text(label)
                            .size(13)
                            .font(FONT_UI_BOLD)
                            .color(SpotifyPalette::TEXT)
                            .width(Length::Fill),
                        text(val).size(12).color(SpotifyPalette::SUBTEXT),
                        icons::icon(icons::CHEVRON_RIGHT, 11.0, SpotifyPalette::SUBTEXT),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([12, 12])
                .style(|_, status| button::Style {
                    background: Some(Background::Color(
                        if matches!(status, button::Status::Hovered) {
                            SpotifyPalette::HIGHLIGHT_ELEVATED
                        } else {
                            SpotifyPalette::NAV_PILL
                        },
                    )),
                    border: Border {
                        radius: 8.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(msg)
            };

            let trim_max = tr_a.duration_secs.saturating_sub(8).clamp(15, 180);
            let trim_val = self.draft_transition.out_trim_secs.min(trim_max as u16);
            let exit_sec_a = tr_a.duration_secs.saturating_sub(trim_val as u32);
            let skip_max = tr_b.duration_secs.saturating_sub(15).clamp(15, 240);
            let skip_val = self.draft_transition.in_skip_secs.min(skip_max as u16);

            let cue_a_box = container(
                column![
                    row![
                        text(self.tr("Точка выхода трека A", "Track A exit cue"))
                            .size(12)
                            .font(FONT_UI_BOLD)
                            .color(SpotifyPalette::TEXT),
                        Space::with_width(Length::Fill),
                        text(format!(
                            "{} (-{}{})",
                            format_duration(exit_sec_a),
                            trim_val,
                            self.tr("с", "s")
                        ))
                        .size(12)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::BUTTON_ACTIVE),
                    ]
                    .align_y(Alignment::Center),
                    slider(0..=trim_max as u16, trim_val, Message::SetTransitionOutTrim)
                        .step(1u16)
                        .style(spotify_slider_style),
                ]
                .spacing(6),
            )
            .padding([10, 12])
            .style(|_| container::Style {
                background: Some(Background::Color(SpotifyPalette::NAV_PILL)),
                border: Border {
                    radius: 8.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            });

            let cue_b_box = container(
                column![
                    row![
                        text(self.tr("Старт трека B (можно не с 0:00)", "Track B start cue (skip intro)"))
                            .size(12)
                            .font(FONT_UI_BOLD)
                            .color(SpotifyPalette::TEXT),
                        Space::with_width(Length::Fill),
                        text(format_duration(skip_val as u32))
                            .size(12)
                            .font(FONT_UI_BOLD)
                            .color(Color::from_rgb(0.98, 0.84, 0.38)),
                    ]
                    .align_y(Alignment::Center),
                    slider(0..=skip_max as u16, skip_val, Message::SetTransitionInSkip)
                        .step(1u16)
                        .style(spotify_slider_style),
                ]
                .spacing(6),
            )
            .padding([10, 12])
            .style(|_| container::Style {
                background: Some(Background::Color(SpotifyPalette::NAV_PILL)),
                border: Border {
                    radius: 8.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            });

            column![
                track_row(tr_a, bpm_a, key_a, col_a),
                container(
                    text(format!(
                        "{compat_lbl} • {bpm_a} → {bpm_b} BPM ({:.1}{})",
                        self.draft_transition.overlap_secs(bpm_a),
                        self.tr("с", "s")
                    ))
                    .size(11)
                    .font(FONT_UI_BOLD)
                    .color(compat_col),
                )
                .padding([4, 10])
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.05))),
                    border: Border {
                        radius: 10.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
                wave_box,
                track_row(tr_b, bpm_b, key_b, col_b),
                cue_a_box,
                cue_b_box,
                text(self.tr("Пресеты", "Presets"))
                    .size(12)
                    .font(FONT_UI_BOLD)
                    .color(SpotifyPalette::SUBTEXT),
                row![
                    preset_btn(MixPreset::Auto),
                    preset_btn(MixPreset::Fade),
                    preset_btn(MixPreset::Rise),
                    preset_btn(MixPreset::Blend),
                ]
                .spacing(6),
                row![
                    preset_btn(MixPreset::Slam),
                    preset_btn(MixPreset::Wave),
                    preset_btn(MixPreset::Melt),
                ]
                .spacing(6),
                param_row(
                    self.tr("Эффекты (DSP)", "Effects (DSP)"),
                    self.draft_transition.fx_effect.clone(),
                    Color::from_rgb(0.66, 0.42, 0.98),
                    Message::CycleTransitionFx,
                ),
                param_row(
                    self.tr("Луп (Beat Loop)", "Beat Loop"),
                    self.draft_transition.loop_mode.clone(),
                    Color::from_rgb(0.24, 0.85, 0.72),
                    Message::CycleTransitionLoop,
                ),
                param_row(
                    self.tr("Фильтр (Biquad)", "Filter (Biquad)"),
                    self.draft_transition.filter_mode.clone(),
                    Color::from_rgb(0.86, 0.42, 0.90),
                    Message::CycleTransitionFilter,
                ),
                param_row(
                    self.tr("Эквалайзер", "Equalizer"),
                    self.draft_transition.eq_mode.clone(),
                    Color::from_rgb(0.95, 0.72, 0.25),
                    Message::CycleTransitionEq,
                ),
                param_row(
                    self.tr("Громкость", "Volume curve"),
                    self.draft_transition.volume_curve.clone(),
                    Color::from_rgb(0.32, 0.70, 0.96),
                    Message::CycleTransitionVolume,
                ),
            ]
            .spacing(10)
            .into()
        } else {
            text(self.tr("Выберите переход «Авто» между треками", "Select a track transition to edit"))
                .size(13)
                .color(SpotifyPalette::SUBTEXT)
                .into()
        };

        container(
            column![
                header,
                scrollable(body)
                    .height(Length::Fill)
                    .style(spotify_scrollbar_style),
            ]
            .spacing(14)
            .padding(16),
        )
        .width(Length::Fixed(Layout::RIGHT_PANEL_WIDTH))
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(SpotifyPalette::MAIN)),
            border: Border {
                radius: Layout::PANEL_RADIUS.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
    }

    fn view_connect_panel(&self) -> Element<'_, Message> {
        let is_logged_in = self.user_profile.is_some();
        let audio_ready = self.engine.as_ref().is_some_and(|e| e.is_ready());

        // Minimal frameless top chrome matching desktop login overlay (••• on left, — □ × on right)
        let win_btn = |svg_bytes: &'static [u8], is_close: bool, msg: Message| {
            button(
                container(icons::icon(svg_bytes, 14.0, SpotifyPalette::TEXT))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fixed(42.0))
            .height(Length::Fixed(36.0))
            .padding(0)
            .style(move |_, status| {
                let bg = match (is_close, status) {
                    (true, button::Status::Hovered | button::Status::Pressed) => {
                        Color::from_rgb(0.91, 0.07, 0.14)
                    }
                    (false, button::Status::Hovered | button::Status::Pressed) => {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.12)
                    }
                    _ => Color::TRANSPARENT,
                };
                button::Style {
                    background: Some(Background::Color(bg)),
                    border: Border {
                        radius: 6.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            })
            .on_press(msg)
        };

        let top_chrome = row![
            button(icons::icon(icons::MORE_DOTS_16, 16.0, SpotifyPalette::SUBTEXT))
                .padding([8, 12])
                .style(|_, status| button::Style {
                    background: Some(Background::Color(
                        if matches!(status, button::Status::Hovered) {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.08)
                        } else {
                            Color::TRANSPARENT
                        },
                    )),
                    border: Border {
                        radius: 8.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Message::ToggleDevSettings),
            mouse_area(Space::new(Length::Fill, Length::Fixed(38.0))).on_press(Message::WindowDrag),
            win_btn(icons::WIN_MINIMIZE, false, Message::WindowMinimize),
            win_btn(
                if self.window_maximized {
                    icons::WIN_RESTORE
                } else {
                    icons::WIN_MAXIMIZE
                },
                false,
                Message::WindowToggleMaximize,
            ),
            win_btn(icons::WIN_CLOSE, true, Message::WindowClose),
        ]
        .padding([4, 8])
        .align_y(Alignment::Center);

        let lang_selector = |compact: bool| {
            let is_en = self.is_en();
            let lang_chip = move |label: &'static str, code: &'static str, selected: bool| {
                button(
                    text(label)
                        .size(if compact { 11 } else { 12 })
                        .font(FONT_UI_BOLD)
                        .color(if selected {
                            Color::from_rgb(0.04, 0.04, 0.04)
                        } else {
                            SpotifyPalette::SUBTEXT
                        }),
                )
                .padding(if compact { [4, 10] } else { [5, 12] })
                .style(move |_, status| button::Style {
                    background: Some(Background::Color(if selected {
                        SpotifyPalette::BUTTON_ACTIVE
                    } else if matches!(status, button::Status::Hovered) {
                        SpotifyPalette::HIGHLIGHT_ELEVATED
                    } else {
                        SpotifyPalette::NAV_PILL
                    })),
                    border: Border {
                        radius: 12.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Message::SetLanguage(code.to_string()))
            };
            row![
                lang_chip(if compact { "RU" } else { "Русский" }, "ru", !is_en),
                lang_chip(if compact { "EN" } else { "English" }, "en", is_en),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
        };

        let brand_row = row![
            image(iced::widget::image::Handle::from_bytes(APP_LOGO_TOPBAR_PNG))
                .width(Length::Fixed(32.0))
                .height(Length::Fixed(32.0))
                .filter_method(image::FilterMethod::Linear)
                .content_fit(iced::ContentFit::Contain),
            text("Rustify")
                .size(26)
                .font(FONT_TITLE_EXTRABOLD)
                .color(SpotifyPalette::TEXT),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let initial_lang_bar = row![
            text(self.tr("Язык / Language:", "Language:"))
                .size(11)
                .font(FONT_UI_BOLD)
                .color(SpotifyPalette::SUBTEXT),
            lang_selector(false),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let headline_text = if let Some(prof) = &self.user_profile {
            if self.is_en() {
                format!("Welcome back,\n{}!", prof.display_name)
            } else {
                format!("С возвращением,\n{}!", prof.display_name)
            }
        } else {
            self.tr(
                "Миллионы треков.\nБесплатно в Rustify.",
                "Millions of songs.\nFree on Rustify.",
            )
            .to_string()
        };

        let login_label = if self.is_connecting {
            self.tr("Ожидание браузера...", "Waiting for browser...")
        } else if is_logged_in {
            self.tr("Обновить вход  ↗", "Refresh login  ↗")
        } else {
            self.tr("Войти  ↗", "Log in  ↗")
        };

        let mut login_btn = button(
            container(
                text(login_label)
                    .size(15)
                    .font(FONT_UI_BOLD)
                    .color(Color::from_rgb(0.03, 0.03, 0.03)),
            )
            .align_x(Alignment::Center),
        )
        .width(Length::Fixed(186.0))
        .padding([13, 22])
        .style(|_, status| button::Style {
            background: Some(Background::Color(
                if matches!(status, button::Status::Hovered) {
                    Color::from_rgb(59.0 / 255.0, 228.0 / 255.0, 119.0 / 255.0)
                } else {
                    SpotifyPalette::BUTTON_ACTIVE
                },
            )),
            border: Border {
                radius: 26.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });
        if !self.is_connecting {
            login_btn = login_btn.on_press(Message::StartLogin);
        }

        let action_area: Element<'_, Message> = if self.is_connecting {
            let mut connecting_col = column![
                row![
                    login_btn,
                    button(
                        text(self.tr("Отмена", "Cancel"))
                            .size(13)
                            .font(FONT_UI_BOLD)
                            .color(SpotifyPalette::TEXT),
                    )
                    .padding([12, 16])
                    .style(|_, status| button::Style {
                        background: Some(Background::Color(
                            if matches!(status, button::Status::Hovered) {
                                Color::from_rgba(0.91, 0.15, 0.22, 0.35)
                            } else {
                                Color::from_rgba(1.0, 1.0, 1.0, 0.10)
                            },
                        )),
                        border: Border {
                            radius: 24.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .on_press(Message::CancelLogin),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(8)
            .align_x(Alignment::Center);

            if self.pending_pkce_verifier.is_some() {
                connecting_col = connecting_col.push(
                    container(
                        column![
                            text(self.tr(
                                "Если браузер не вернул в приложение — вставьте ссылку из адресной строки (?code=...):",
                                "If the browser didn't redirect back — paste the URL from the address bar (?code=...):",
                            ))
                                .size(11)
                                .color(SpotifyPalette::SUBTEXT)
                                .align_x(iced::alignment::Horizontal::Center),
                            row![
                                with_paste(
                                    text_input("rustify://callback?code=...", &self.login_callback_input)
                                        .on_input(Message::LoginCallbackInputChanged)
                                        .padding([7, 10])
                                        .size(12)
                                        .width(Length::Fill),
                                    &self.login_callback_input,
                                    Message::LoginCallbackInputChanged,
                                ),
                                paste_pill_btn(PasteField::LoginCallback, self.tr("Вставить", "Paste")),
                                button(
                                    text(self.tr("Ок", "OK"))
                                        .size(12)
                                        .font(FONT_UI_BOLD)
                                        .color(SpotifyPalette::SIDEBAR),
                                )
                                .padding([7, 12])
                                .style(|_, status| button::Style {
                                    background: Some(Background::Color(
                                        if matches!(status, button::Status::Hovered) {
                                            Color::from_rgb(59.0 / 255.0, 228.0 / 255.0, 119.0 / 255.0)
                                        } else {
                                            SpotifyPalette::BUTTON_ACTIVE
                                        },
                                    )),
                                    border: Border {
                                        radius: 8.0.into(),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                })
                                .on_press(Message::SubmitManualCallback),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        ]
                        .spacing(6)
                        .width(Length::Fixed(290.0)),
                    )
                    .padding([8, 10])
                    .style(|_| container::Style {
                        background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.04))),
                        border: Border {
                            radius: 8.0.into(),
                            width: 1.0,
                            color: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
                        },
                        ..Default::default()
                    }),
                );
            }
            connecting_col.into()
        } else {
            login_btn.into()
        };

        let settings_toggle_label = if self.show_dev_settings {
            self.tr("Скрыть пошаговую настройку", "Hide setup wizard")
        } else {
            self.tr("Пошаговая настройка (3 шага)", "Step-by-step setup (3 steps)")
        };

        let mut left_col = column![
            brand_row,
            initial_lang_bar,
            text(headline_text)
                .size(22)
                .font(FONT_TITLE_EXTRABOLD)
                .color(SpotifyPalette::TEXT)
                .align_x(iced::alignment::Horizontal::Center),
            Space::with_height(2.0),
            action_area,
            column![
                text(self.tr("Впервые в Rustify?", "New to Rustify?"))
                    .size(12)
                    .color(SpotifyPalette::SUBTEXT),
                button(
                    text(self.tr("Зарегистрироваться  ↗", "Sign up  ↗"))
                        .size(12)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::TEXT),
                )
                .padding([3, 8])
                .style(|_, status| button::Style {
                    background: Some(Background::Color(
                        if matches!(status, button::Status::Hovered) {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.08)
                        } else {
                            Color::TRANSPARENT
                        },
                    )),
                    border: Border {
                        radius: 8.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Message::OpenSignUp),
            ]
            .spacing(2)
            .align_x(Alignment::Center),
            button(
                text(settings_toggle_label)
                    .size(12)
                    .font(FONT_UI_BOLD)
                    .color(SpotifyPalette::SUBTEXT),
            )
            .padding([4, 12])
            .style(|_, status| button::Style {
                background: Some(Background::Color(
                    if matches!(status, button::Status::Hovered) {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.08)
                    } else {
                        Color::TRANSPARENT
                    },
                )),
                border: Border {
                    radius: 10.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_press(Message::ToggleDevSettings),
        ]
        .spacing(14)
        .align_x(Alignment::Center)
        .width(Length::FillPortion(1));

        if is_logged_in || self.auth_config.refresh_token.is_some() {
            left_col = left_col.push(
                button(
                    text(if is_logged_in {
                        self.tr("Вернуться в плеер", "Back to player")
                    } else {
                        self.tr("Продолжить без входа", "Continue offline")
                    })
                    .size(12)
                    .font(FONT_UI_BOLD)
                    .color(SpotifyPalette::BUTTON_ACTIVE),
                )
                .padding([5, 14])
                .style(|_, status| button::Style {
                    background: Some(Background::Color(
                        if matches!(status, button::Status::Hovered) {
                            Color::from_rgba(30.0 / 255.0, 215.0 / 255.0, 96.0 / 255.0, 0.14)
                        } else {
                            Color::TRANSPARENT
                        },
                    )),
                    border: Border {
                        radius: 12.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Message::ToggleConnectModal),
            );
        }

        let qr_box = container(
            image(iced::widget::image::Handle::from_bytes(LOGIN_QR_PNG))
                .width(Length::Fixed(164.0))
                .height(Length::Fixed(164.0))
                .filter_method(image::FilterMethod::Linear)
                .content_fit(iced::ContentFit::Contain),
        )
        .padding(8)
        .style(|_| container::Style {
            background: Some(Background::Color(Color::WHITE)),
            border: Border {
                radius: 12.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });

        let right_col = column![
            qr_box,
            text(self.tr("Чтобы войти,\nотсканируй код", "Scan to log in\non your phone"))
                .size(16)
                .font(FONT_TITLE_EXTRABOLD)
                .color(SpotifyPalette::TEXT)
                .align_x(iced::alignment::Horizontal::Center),
            container(
                text(self.tr(
                    "Просто используй камеру или приложение для сканирования QR-кодов на телефоне.",
                    "Point your phone camera at the QR code to sign in with Spotify.",
                ))
                .size(12)
                .color(SpotifyPalette::SUBTEXT)
                .align_x(iced::alignment::Horizontal::Center),
            )
            .width(Length::Fixed(245.0)),
        ]
        .spacing(14)
        .align_x(Alignment::Center)
        .width(Length::FillPortion(1));

        let divider = container(Space::new(1.0, 250.0)).style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.10))),
            ..Default::default()
        });

        let two_cols = row![left_col, divider, right_col]
            .spacing(28)
            .align_y(Alignment::Center)
            .width(Length::Fill);

        let mut card_col = column![two_cols]
            .spacing(18)
            .align_x(Alignment::Center);

        if self.show_dev_settings {
            let has_cid = !self.client_id_input.trim().is_empty();
            let web_badge = if is_logged_in {
                self.tr("Web API: Подключён", "Web API: Connected")
            } else if self.is_connecting {
                self.tr("Web API: Подключение...", "Web API: Connecting...")
            } else {
                self.tr("Web API: Не подключён", "Web API: Disconnected")
            };
            let audio_badge = if audio_ready {
                self.tr("Звук: Готово", "Audio: Ready").to_string()
            } else {
                format!("{}: {}", self.tr("Звук", "Audio"), self.soloist_status)
            };
            let rpc_status = self
                .discord_rpc
                .as_ref()
                .map(|r| r.status())
                .unwrap_or(DiscordRpcStatus::NotRunning);
            let (discord_badge, discord_color) = match &rpc_status {
                DiscordRpcStatus::Connected => (
                    self.tr("Discord: Подключён", "Discord: Connected"),
                    SpotifyPalette::BUTTON_ACTIVE,
                ),
                DiscordRpcStatus::PermissionDenied => (
                    self.tr("Discord: От админа (нет доступа)", "Discord: Admin blocked"),
                    Color::from_rgb(1.0, 0.72, 0.30),
                ),
                DiscordRpcStatus::Connecting => (
                    self.tr("Discord: Поиск...", "Discord: Searching..."),
                    SpotifyPalette::SUBTEXT,
                ),
                DiscordRpcStatus::NotRunning => (
                    self.tr("Discord: Не найден", "Discord: Not running"),
                    SpotifyPalette::SUBTEXT,
                ),
                DiscordRpcStatus::Error(_) => (
                    self.tr("Discord: Ошибка", "Discord: Error"),
                    Color::from_rgb(1.0, 0.55, 0.58),
                ),
            };

            let status_pill = |label: String, col: Color| {
                container(text(label).size(11).font(FONT_UI_BOLD).color(col))
                    .padding([5, 10])
                    .style(|_| container::Style {
                        background: Some(Background::Color(SpotifyPalette::NAV_PILL)),
                        border: Border {
                            radius: 12.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
            };

            let status_row = row![
                status_pill(
                    web_badge.to_string(),
                    if is_logged_in {
                        SpotifyPalette::BUTTON_ACTIVE
                    } else {
                        SpotifyPalette::SUBTEXT
                    }
                ),
                status_pill(
                    audio_badge,
                    if audio_ready {
                        SpotifyPalette::BUTTON_ACTIVE
                    } else {
                        Color::from_rgb(1.0, 0.78, 0.35)
                    }
                ),
                status_pill(discord_badge.to_string(), discord_color),
                Space::with_width(Length::Fill),
                lang_selector(true),
                button(
                    text(self.tr("Обновить сессию", "Refresh session"))
                        .size(11)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::TEXT),
                )
                .padding([5, 12])
                .style(|_, status| button::Style {
                    background: Some(Background::Color(
                        if matches!(status, button::Status::Hovered) {
                            SpotifyPalette::HIGHLIGHT_ELEVATED
                        } else {
                            SpotifyPalette::NAV_PILL
                        },
                    )),
                    border: Border {
                        radius: 12.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Message::RetryConnection),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            let step_tab = |idx: u8, title: &str, done: bool| {
                let active = self.setup_step == idx;
                let badge = if done {
                    format!("• {title}")
                } else {
                    title.to_string()
                };
                button(
                    text(badge)
                        .size(12)
                        .font(FONT_UI_BOLD)
                        .color(if active {
                            Color::from_rgb(0.04, 0.04, 0.04)
                        } else if done {
                            SpotifyPalette::BUTTON_ACTIVE
                        } else {
                            SpotifyPalette::TEXT
                        }),
                )
                .padding([7, 14])
                .style(move |_, status| button::Style {
                    background: Some(Background::Color(if active {
                        SpotifyPalette::BUTTON_ACTIVE
                    } else if matches!(status, button::Status::Hovered) {
                        SpotifyPalette::HIGHLIGHT_ELEVATED
                    } else {
                        SpotifyPalette::NAV_PILL
                    })),
                    border: Border {
                        radius: 16.0.into(),
                        width: 1.0,
                        color: if done && !active {
                            Color::from_rgba(30.0 / 255.0, 215.0 / 255.0, 96.0 / 255.0, 0.45)
                        } else {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.08)
                        },
                    },
                    ..Default::default()
                })
                .on_press(Message::SetSetupStep(idx))
            };

            let steps_bar = row![
                step_tab(0, self.tr("1. Client ID", "1. Client ID"), has_cid),
                step_tab(1, self.tr("2. Вход Spotify", "2. Spotify Login"), is_logged_in),
                step_tab(2, self.tr("3. Звук и Discord", "3. Audio & Discord"), audio_ready),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            let nav_pill_btn = |label: &'static str, msg: Message, primary: bool| {
                button(
                    text(label)
                        .size(12)
                        .font(FONT_UI_BOLD)
                        .color(if primary {
                            Color::from_rgb(0.04, 0.04, 0.04)
                        } else {
                            SpotifyPalette::TEXT
                        }),
                )
                .padding([8, 14])
                .style(move |_, status| button::Style {
                    background: Some(Background::Color(if primary {
                        if matches!(status, button::Status::Hovered) {
                            Color::from_rgb(59.0 / 255.0, 228.0 / 255.0, 119.0 / 255.0)
                        } else {
                            SpotifyPalette::BUTTON_ACTIVE
                        }
                    } else if matches!(status, button::Status::Hovered) {
                        SpotifyPalette::HIGHLIGHT_ELEVATED
                    } else {
                        SpotifyPalette::NAV_PILL
                    })),
                    border: Border {
                        radius: 16.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(msg)
            };

            let logs_btn = button(
                text(self.tr("Открыть логи", "Open logs"))
                    .size(12)
                    .font(FONT_UI_BOLD)
                    .color(SpotifyPalette::SUBTEXT),
            )
            .padding([8, 12])
            .style(|_, status| button::Style {
                background: Some(Background::Color(
                    if matches!(status, button::Status::Hovered) {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.08)
                    } else {
                        Color::TRANSPARENT
                    },
                )),
                border: Border {
                    radius: 14.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_press(Message::OpenLogFile);

            let step_body: Element<'_, Message> = match self.setup_step {
                0 => {
                    let mut s1 = column![
                        text(self.tr(
                            "Шаг 1 из 3 — Подключи свой Spotify App (делается один раз)",
                            "Step 1 of 3 — Create your Spotify App (one-time setup)",
                        ))
                            .size(14)
                            .font(FONT_UI_BOLD)
                            .color(SpotifyPalette::TEXT),
                        text(self.tr(
                            "1. Открой Spotify Developer Dashboard (нужен аккаунт с активным Premium).\n2. Нажми Create app, в поле Redirect URI вставь ровно: rustify://callback\n3. Отметь Web API, нажми Save, скопируй Client ID и вставь в поле ниже.",
                            "1. Open Spotify Developer Dashboard (requires a Spotify Premium account).\n2. Click Create app and set Redirect URI to: rustify://callback\n3. Check Web API, click Save, copy your Client ID and paste it below.",
                        ))
                            .size(12)
                            .color(SpotifyPalette::SUBTEXT),
                        row![
                            nav_pill_btn(
                                self.tr("Открыть Spotify Dashboard  ↗", "Open Spotify Dashboard  ↗"),
                                Message::OpenSpotifyDashboard,
                                false,
                            ),
                            nav_pill_btn(
                                self.tr("Копировать rustify://callback", "Copy rustify://callback"),
                                Message::CopyRedirectUri,
                                false,
                            ),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(8);
                    if let Some(note) = &self.setup_notice {
                        s1 = s1.push(
                            text(note)
                                .size(11)
                                .font(FONT_UI_BOLD)
                                .color(SpotifyPalette::BUTTON_ACTIVE),
                        );
                    }
                    s1 = s1.push(
                        column![
                            text(self.tr(
                                "Spotify Client ID (обязательно для входа)",
                                "Spotify Client ID (required to sign in)",
                            ))
                                .size(12)
                                .font(FONT_UI_BOLD)
                                .color(SpotifyPalette::SUBTEXT),
                            row![
                                with_paste(
                                    text_input(
                                        self.tr("Вставьте ваш 32-символьный Client ID...", "Paste your 32-char Client ID..."),
                                        &self.client_id_input,
                                    )
                                        .on_input(Message::ClientIdChanged)
                                        .padding([9, 12])
                                        .size(13)
                                        .width(Length::Fill),
                                    &self.client_id_input,
                                    Message::ClientIdChanged,
                                ),
                                paste_pill_btn(PasteField::ClientId, self.tr("Вставить", "Paste")),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        ]
                        .spacing(4),
                    );
                    s1 = s1.push(
                        row![
                            nav_pill_btn(
                                self.tr("Далее: Шаг 2 (Вход) →", "Next: Step 2 (Login) →"),
                                Message::SetSetupStep(1),
                                true,
                            ),
                            Space::with_width(Length::Fill),
                            logs_btn,
                        ]
                        .align_y(Alignment::Center)
                        .width(Length::Fill),
                    );
                    s1.into()
                }
                1 => {
                    let mut login_step_btn = button(
                        text(if self.is_connecting {
                            self.tr("Ожидание подтверждения в браузере...", "Waiting for browser confirmation...")
                        } else if is_logged_in {
                            self.tr("Повторить вход через Spotify  ↗", "Sign in with Spotify again  ↗")
                        } else {
                            self.tr("Войти через Spotify  ↗", "Log in with Spotify  ↗")
                        })
                        .size(13)
                        .font(FONT_UI_BOLD)
                        .color(Color::from_rgb(0.04, 0.04, 0.04)),
                    )
                    .padding([10, 18])
                    .style(|_, status| button::Style {
                        background: Some(Background::Color(
                            if matches!(status, button::Status::Hovered) {
                                Color::from_rgb(59.0 / 255.0, 228.0 / 255.0, 119.0 / 255.0)
                            } else {
                                SpotifyPalette::BUTTON_ACTIVE
                            },
                        )),
                        border: Border {
                            radius: 18.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    });
                    if !self.is_connecting {
                        login_step_btn = login_step_btn.on_press(Message::StartLogin);
                    }
                    column![
                        text(self.tr(
                            "Шаг 2 из 3 — Авторизуй свой аккаунт Spotify",
                            "Step 2 of 3 — Authorize your Spotify account",
                        ))
                            .size(14)
                            .font(FONT_UI_BOLD)
                            .color(SpotifyPalette::TEXT),
                        text(self.tr(
                            "1. Убедись, что на Шаге 1 вставлен Client ID (если менял — сразу нажимай вход).\n2. Нажми «Войти через Spotify ↗» — откроется браузер, нажми зелёную кнопку Agree.\n3. Браузер предложит открыть Rustify: согласись, и библиотека загрузится сама.",
                            "1. Make sure Step 1 has your Client ID.\n2. Click Log in with Spotify — your browser opens; press Agree.\n3. Allow the browser to open Rustify and your library will sync automatically.",
                        ))
                            .size(12)
                            .color(SpotifyPalette::SUBTEXT),
                        row![
                            login_step_btn,
                            if self.is_connecting {
                                Element::from(nav_pill_btn(
                                    self.tr("Отмена", "Cancel"),
                                    Message::CancelLogin,
                                    false,
                                ))
                            } else {
                                Element::from(Space::with_width(0.0))
                            },
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        row![
                            nav_pill_btn(
                                self.tr("← Назад (Client ID)", "← Back (Client ID)"),
                                Message::SetSetupStep(0),
                                false,
                            ),
                            nav_pill_btn(
                                self.tr("Далее: Шаг 3 (Звук и сеть) →", "Next: Step 3 (Audio) →"),
                                Message::SetSetupStep(2),
                                is_logged_in,
                            ),
                            Space::with_width(Length::Fill),
                            logs_btn,
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .width(Length::Fill),
                    ]
                    .spacing(10)
                    .into()
                }
                _ => {
                    let soloist_input = column![
                        row![
                            text(self.tr(
                                "Soloist API Key (нужен, чтобы музыка играла прямо внутри Rustify)",
                                "Soloist API Key (enables native audio playback inside Rustify)",
                            ))
                                .size(12)
                                .font(FONT_UI_BOLD)
                                .color(SpotifyPalette::SUBTEXT),
                            Space::with_width(Length::Fill),
                            button(
                                text(self.tr("Получить ключ ↗", "Get key ↗"))
                                    .size(11)
                                    .font(FONT_UI_BOLD)
                                    .color(SpotifyPalette::BUTTON_ACTIVE),
                            )
                            .padding([2, 6])
                            .style(|_, _| button::Style {
                                background: None,
                                ..Default::default()
                            })
                            .on_press(Message::OpenSoloistKeyPage),
                        ]
                        .width(Length::Fill)
                        .align_y(Alignment::Center),
                        row![
                            with_paste(
                                text_input(
                                    self.tr("Вставьте Soloist API Key...", "Paste Soloist API Key..."),
                                    &self.soloist_key_input,
                                )
                                    .on_input(Message::SoloistKeyChanged)
                                    .padding([9, 12])
                                    .size(13)
                                    .width(Length::Fill),
                                &self.soloist_key_input,
                                Message::SoloistKeyChanged,
                            ),
                            paste_pill_btn(PasteField::SoloistKey, self.tr("Вставить", "Paste")),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(4);

                    let proxy_input = column![
                        text(self.tr(
                            "Прокси (только если нет системного VPN, иначе оставьте пустым)",
                            "Proxy (only if not using a system VPN, leave blank otherwise)",
                        ))
                            .size(12)
                            .font(FONT_UI_BOLD)
                            .color(SpotifyPalette::SUBTEXT),
                        row![
                            with_paste(
                                text_input(
                                    self.tr("Например http://127.0.0.1:2080 или socks5://...", "e.g. http://127.0.0.1:2080 or socks5://..."),
                                    &self.proxy_input,
                                )
                                    .on_input(Message::ProxyChanged)
                                    .padding([9, 12])
                                    .size(13)
                                    .width(Length::Fill),
                                &self.proxy_input,
                                Message::ProxyChanged,
                            ),
                            paste_pill_btn(PasteField::Proxy, self.tr("Вставить", "Paste")),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(4);

                    let mut audio_btn = button(
                        text(if self.is_activating_audio {
                            self.tr("Запуск Soloist...", "Starting Soloist...")
                        } else if audio_ready {
                            self.tr("Сохранить и перезапустить звук", "Save & restart audio")
                        } else {
                            self.tr("Сохранить и запустить звук", "Save & start audio")
                        })
                        .size(13)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::TEXT),
                    )
                    .padding([9, 18])
                    .style(|_, status| button::Style {
                        background: Some(Background::Color(
                            if matches!(status, button::Status::Hovered) {
                                SpotifyPalette::HIGHLIGHT_ELEVATED
                            } else {
                                SpotifyPalette::NAV_PILL
                            },
                        )),
                        border: Border {
                            radius: 18.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    });
                    if !self.is_activating_audio {
                        audio_btn = audio_btn.on_press(Message::SaveAndStartSoloist);
                    }

                    let mut s3 = column![
                        text(self.tr(
                            "Шаг 3 из 3 — Встроенный звук, Прокси и Discord RPC",
                            "Step 3 of 3 — Audio, Proxy, Language & Discord RPC",
                        ))
                            .size(14)
                            .font(FONT_UI_BOLD)
                            .color(SpotifyPalette::TEXT),
                        row![
                            text(self.tr("Язык интерфейса:", "Interface language:"))
                                .size(12)
                                .font(FONT_UI_BOLD)
                                .color(SpotifyPalette::SUBTEXT),
                            lang_selector(false),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                        soloist_input,
                        proxy_input,
                    ]
                    .spacing(8);

                    if matches!(rpc_status, DiscordRpcStatus::PermissionDenied) {
                        s3 = s3.push(
                            container(
                                text(self.tr(
                                    "Discord запущен от имени администратора — Windows блокирует подключение статуса прослушивания. Снимите «Запуск от имени администратора» в свойствах Discord (или запустите Rustify от администратора).",
                                    "Discord is running as Administrator — Windows blocks pipe access for normal apps. Uncheck Run as Administrator on Discord or run Rustify as Admin.",
                                ))
                                    .size(11)
                                    .color(Color::from_rgb(1.0, 0.78, 0.35)),
                            )
                            .padding([7, 10])
                            .width(Length::Fill)
                            .style(|_| container::Style {
                                background: Some(Background::Color(Color::from_rgba(1.0, 0.72, 0.25, 0.10))),
                                border: Border {
                                    radius: 8.0.into(),
                                    width: 1.0,
                                    color: Color::from_rgba(1.0, 0.72, 0.25, 0.35),
                                },
                                ..Default::default()
                            }),
                        );
                    }

                    s3 = s3.push(
                        row![
                            nav_pill_btn(
                                self.tr("← Назад (Вход)", "← Back (Login)"),
                                Message::SetSetupStep(1),
                                false,
                            ),
                            audio_btn,
                            Space::with_width(Length::Fill),
                            logs_btn,
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .width(Length::Fill),
                    );
                    s3.into()
                }
            };

            card_col = card_col.push(
                container(
                    column![
                        horizontal_rule(1),
                        status_row,
                        steps_bar,
                        step_body,
                    ]
                    .spacing(12)
                    .width(Length::Fill),
                )
                .width(Length::Fill)
                .padding([14, 16])
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.28))),
                    border: Border {
                        radius: 10.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            );
        }

        if let Some(err) = &self.auth_error {
            card_col = card_col.push(
                container(text(err).size(13).color(Color::from_rgb(1.0, 0.55, 0.58)))
                    .padding(10)
                    .width(Length::Fill)
                    .style(|_| container::Style {
                        background: Some(Background::Color(Color::from_rgba(0.9, 0.15, 0.2, 0.16))),
                        border: Border {
                            radius: 8.0.into(),
                            width: 1.0,
                            color: Color::from_rgba(0.9, 0.2, 0.25, 0.45),
                        },
                        ..Default::default()
                    }),
            );
        }

        let card = container(card_col)
            .width(Length::Fixed(690.0))
            .padding([36, 38])
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgb(0.071, 0.071, 0.075))),
                border: Border {
                    radius: 12.0.into(),
                    width: 1.0,
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
                },
                ..Default::default()
            });

        container(
            column![
                top_chrome,
                scrollable(
                    container(card)
                        .width(Length::Fill)
                        .padding([24, 24])
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                )
                .height(Length::Fill)
                .style(spotify_scrollbar_style),
            ]
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.03, 0.04, 0.05, 0.80))),
            ..Default::default()
        })
        .into()
    }

    // --- 5. BOTTOM NOW PLAYING BAR (80px) ---
    fn view_player_bar(&self) -> Element<'_, Message> {
        let (title, artist, dur, liked, cover_url) = match &self.now_playing {
            Some(tr) => (
                tr.title.as_str(),
                tr.artist.as_str(),
                tr.duration_secs as f32,
                tr.liked,
                tr.cover_url.as_deref(),
            ),
            None => ("Nothing playing", "", 100.0, false, None),
        };

        let mini_cover_box = self.cover_box(cover_url, 56.0, 4.0);
        let mini_cover: Element<'_, Message> = match &self.now_playing {
            Some(tr) if tr.cover_url.as_deref().is_some_and(|u| !u.is_empty()) => {
                let u = tr.cover_url.clone().unwrap_or_default();
                button(mini_cover_box)
                    .padding(0)
                    .style(|_, _| button::Style {
                        background: None,
                        ..Default::default()
                    })
                    .on_press(Message::OpenCoverLightbox(
                        u,
                        tr.album.clone(),
                        tr.artist.clone(),
                    ))
                    .into()
            }
            _ => mini_cover_box,
        };

        let mut left_track = row![
            mini_cover,
            column![
                text(truncate(title, 26))
                    .size(14)
                    .font(FONT_UI_BOLD)
                    .color(SpotifyPalette::TEXT),
                text(truncate(artist, 30))
                    .size(12)
                    .color(SpotifyPalette::SUBTEXT),
            ]
            .spacing(2),
            button(icons::icon(
                if liked {
                    icons::CHECK_CIRCLE_16
                } else {
                    icons::PLUS_CIRCLE_16
                },
                16.0,
                if liked {
                    SpotifyPalette::BUTTON_ACTIVE
                } else {
                    SpotifyPalette::SUBTEXT
                },
            ))
            .padding(6)
            .style(|_, _| button::Style {
                background: None,
                ..Default::default()
            })
            .on_press(Message::ToggleLikeCurrent),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .width(Length::FillPortion(3));
        if self.mix_active_progress.is_some() {
            let pulse = 0.55 + 0.45 * (self.anim_tick as f32 * 0.2).sin();
            left_track = left_track.push(
                container(
                    text("MIX")
                        .size(10)
                        .font(FONT_UI_BOLD)
                        .color(SpotifyPalette::BUTTON_ACTIVE),
                )
                .padding([3, 8])
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(
                        30.0 / 255.0,
                        215.0 / 255.0,
                        96.0 / 255.0,
                        0.12 + 0.10 * pulse,
                    ))),
                    border: Border {
                        radius: 10.0.into(),
                        width: 1.0,
                        color: Color::from_rgba(30.0 / 255.0, 215.0 / 255.0, 96.0 / 255.0, 0.5),
                    },
                    ..Default::default()
                }),
            );
        }

        let repeat_icon = if self.repeat_mode == 2 {
            icons::REPEAT_ONE_16
        } else {
            icons::REPEAT_16
        };

        let controls = row![
            svg_toggle_btn(icons::SHUFFLE_16, 16.0, self.shuffle, Message::ToggleShuffle),
            svg_ctrl_btn(icons::PREV_16, 16.0, Message::PrevTrack),
            button(
                container(icons::icon(
                    if self.is_playing {
                        icons::PAUSE_16
                    } else {
                        icons::PLAY_16
                    },
                    15.0,
                    SpotifyPalette::SIDEBAR,
                ))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .padding(iced::Padding {
                    top: 0.0,
                    right: 0.0,
                    bottom: 0.0,
                    left: if self.is_playing { 0.0 } else { 2.0 },
                }),
            )
            .padding(0)
            .width(Length::Fixed(34.0))
            .height(Length::Fixed(34.0))
            .style(|_, status| {
                let bg = if matches!(status, button::Status::Hovered) {
                    Color::from_rgb(0.92, 0.92, 0.92)
                } else {
                    SpotifyPalette::TEXT
                };
                button::Style {
                    background: Some(Background::Color(bg)),
                    border: Border {
                        radius: 17.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            })
            .on_press(Message::TogglePlay),
            svg_ctrl_btn(icons::NEXT_16, 16.0, Message::NextTrack),
            svg_toggle_btn(repeat_icon, 16.0, self.repeat_mode > 0, Message::CycleRepeat),
        ]
        .spacing(18)
        .align_y(Alignment::Center);

        let progress = row![
            text(format_duration(self.position_secs as u32))
                .size(11)
                .color(SpotifyPalette::SUBTEXT),
            slider(0.0..=dur.max(1.0), self.position_secs, Message::Seek)
                .width(Length::Fill)
                .height(14.0)
                .style(spotify_slider_style),
            text(format_duration(dur as u32))
                .size(11)
                .color(SpotifyPalette::SUBTEXT),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let center_controls = column![controls, progress]
            .spacing(4)
            .align_x(Alignment::Center)
            .width(Length::FillPortion(4));

        let vol_icon = if self.muted || self.volume <= 0.5 {
            icons::VOLUME_MUTE_16
        } else if self.volume < 35.0 {
            icons::VOLUME_LOW_16
        } else if self.volume < 70.0 {
            icons::VOLUME_MED_16
        } else {
            icons::VOLUME_HIGH_16
        };

        let fade_label = if self.crossfade_secs == 0 {
            self.tr("Переход", "Crossfade").to_string()
        } else {
            format!("{}{}", self.crossfade_secs, self.tr("с", "s"))
        };
        let fade_color = if self.crossfade_secs > 0 {
            SpotifyPalette::BUTTON_ACTIVE
        } else {
            SpotifyPalette::SUBTEXT
        };

        let right_controls = row![
            Space::with_width(Length::Fill),
            button(
                text(fade_label)
                    .size(11)
                    .font(FONT_UI_BOLD)
                    .color(fade_color),
            )
            .padding([3, 8])
            .style(|_, status| button::Style {
                background: Some(Background::Color(
                    if matches!(status, button::Status::Hovered) {
                        SpotifyPalette::TINT_SUBTLE
                    } else {
                        Color::TRANSPARENT
                    },
                )),
                border: Border {
                    radius: 10.0.into(),
                    width: 1.0,
                    color: SpotifyPalette::NAV_PILL,
                },
                ..Default::default()
            })
            .on_press(Message::CycleCrossfade),
            svg_toggle_btn(
                icons::VIDEO_16,
                16.0,
                self.route == Route::Video,
                Message::ToggleVideo,
            ),
            svg_toggle_btn(
                icons::NOW_PLAYING_VIEW_16,
                16.0,
                self.right_panel == RightPanel::NowPlaying,
                Message::SetRightPanel(RightPanel::NowPlaying),
            ),
            svg_toggle_btn(
                icons::LYRICS_16,
                16.0,
                self.route == Route::Lyrics,
                Message::ToggleLyrics,
            ),
            svg_toggle_btn(
                icons::QUEUE_16,
                16.0,
                self.right_panel == RightPanel::Queue,
                Message::SetRightPanel(RightPanel::Queue),
            ),
            svg_ctrl_btn(icons::DEVICES_16, 16.0, Message::ToggleConnectModal),
            svg_ctrl_btn(vol_icon, 16.0, Message::ToggleMute),
            slider(0.0..=100.0, self.volume, Message::VolumeChanged)
                .width(Length::Fixed(94.0))
                .height(14.0)
                .style(spotify_slider_style),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .width(Length::FillPortion(3));

        container(
            row![left_track, center_controls, right_controls]
                .spacing(16)
                .align_y(Alignment::Center),
        )
        .height(Length::Fixed(Layout::PLAYER_BAR_HEIGHT))
        .padding([8, 16])
        .style(|_| container::Style {
            background: Some(Background::Color(SpotifyPalette::SIDEBAR)),
            ..Default::default()
        })
        .into()
    }
}

fn green_circle_play<'a>(
    size: f32,
    icon_size: f32,
    playing: bool,
    msg: Message,
) -> Element<'a, Message> {
    button(
        container(icons::icon(
            if playing {
                icons::PAUSE_24
            } else {
                icons::PLAY_24
            },
            icon_size,
            SpotifyPalette::SIDEBAR,
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .padding(iced::Padding {
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
            left: if playing { 0.0 } else { 2.0 },
        }),
    )
    .padding(0)
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .style(move |_, status| {
        let bg = if matches!(status, button::Status::Hovered) {
            Color::from_rgb(59.0 / 255.0, 228.0 / 255.0, 119.0 / 255.0)
        } else {
            SpotifyPalette::BUTTON_ACTIVE
        };
        button::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                radius: (size / 2.0).into(),
                ..Default::default()
            },
            ..Default::default()
        }
    })
    .on_press(msg)
    .into()
}

fn nav_chevron_btn<'a>(
    svg_bytes: &'static [u8],
    enabled: bool,
    msg: Message,
) -> Element<'a, Message> {
    let color = if enabled {
        SpotifyPalette::TEXT
    } else {
        SpotifyPalette::BUTTON_DISABLED
    };
    let mut btn = button(icons::icon(svg_bytes, 14.0, color))
        .width(Length::Fixed(32.0))
        .height(Length::Fixed(32.0))
        .style(move |_, status| {
            let bg = if enabled && matches!(status, button::Status::Hovered) {
                SpotifyPalette::NAV_PILL
            } else {
                Color::TRANSPARENT
            };
            button::Style {
                background: Some(Background::Color(bg)),
                border: Border {
                    radius: 16.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        });
    if enabled {
        btn = btn.on_press(msg);
    }
    btn.into()
}

fn filter_chip<'a>(label: &'a str, active: bool, filter: LibraryFilter) -> Element<'a, Message> {
    button(
        text(label)
            .size(11.5)
            .font(FONT_UI_BOLD)
            .color(if active {
                SpotifyPalette::SIDEBAR
            } else {
                SpotifyPalette::TEXT
            }),
    )
    .padding([5, 9])
    .style(move |_, status| {
        let bg = if active {
            SpotifyPalette::TEXT
        } else if matches!(status, button::Status::Hovered) {
            SpotifyPalette::HIGHLIGHT_ELEVATED
        } else {
            SpotifyPalette::MAIN_ELEVATED
        };
        button::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                radius: 16.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    })
    .on_press(Message::SetLibraryFilter(filter))
    .into()
}

fn home_chip<'a>(label: &'a str, active: bool, filter: HomeFilter) -> Element<'a, Message> {
    button(
        text(label)
            .size(13)
            .font(FONT_UI_BOLD)
            .color(if active {
                SpotifyPalette::SIDEBAR
            } else {
                SpotifyPalette::TEXT
            }),
    )
    .padding([6, 14])
    .style(move |_, status| {
        let bg = if active {
            SpotifyPalette::TEXT
        } else if matches!(status, button::Status::Hovered) {
            SpotifyPalette::TINT_ACTIVE
        } else {
            SpotifyPalette::TINT_HOVER
        };
        button::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                radius: 16.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    })
    .on_press(Message::SetHomeFilter(filter))
    .into()
}

fn svg_ctrl_btn<'a>(svg_bytes: &'static [u8], size: f32, msg: Message) -> Element<'a, Message> {
    button(icons::icon(svg_bytes, size, SpotifyPalette::SUBTEXT))
        .padding(4)
        .style(|_, _| button::Style {
            background: None,
            ..Default::default()
        })
        .on_press(msg)
        .into()
}

fn svg_toggle_btn<'a>(
    svg_bytes: &'static [u8],
    size: f32,
    active: bool,
    msg: Message,
) -> Element<'a, Message> {
    let color = if active {
        SpotifyPalette::BUTTON_ACTIVE
    } else {
        SpotifyPalette::SUBTEXT
    };
    button(icons::icon(svg_bytes, size, color))
        .padding(4)
        .style(|_, _| button::Style {
            background: None,
            ..Default::default()
        })
        .on_press(msg)
        .into()
}
