#[cfg(windows)]
use std::collections::VecDeque;
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const DSP_SAMPLE_RATE: f32 = 48_000.0;
const RING_SECS: usize = 12;
const RING_CAP_FRAMES: usize = (DSP_SAMPLE_RATE as usize) * RING_SECS;

#[derive(Debug, Clone)]
pub struct MixDspParams {
    pub active_outro: bool,
    pub progress_u: f32,
    pub bpm: u16,
    pub master_vol: f32,
    pub eq_mode: String,
    pub filter_mode: String,
    pub fx_effect: String,
    pub loop_mode: String,
}

impl Default for MixDspParams {
    fn default() -> Self {
        Self {
            active_outro: false,
            progress_u: 0.0,
            bpm: 120,
            master_vol: 0.75,
            eq_mode: "Нет".into(),
            filter_mode: "Нет".into(),
            fx_effect: "Нет".into(),
            loop_mode: "Нет".into(),
        }
    }
}

#[derive(Debug, Clone)]
struct TailPlayback {
    samples: Vec<[f32; 2]>,
    loop_base_frames: Option<usize>,
    halving_loop: bool,
    read_pos: f32,
    waiting_for_b: bool,
    wait_frames: usize,
    elapsed_frames: usize,
    total_frames: usize,
    bpm: u16,
    master_vol: f32,
    eq_mode: String,
    filter_mode: String,
    fx_effect: String,
}

struct SharedDspState {
    ring: Vec<[f32; 2]>,
    write_idx: usize,
    filled_frames: usize,
    total_pushed: u64,
    outro: MixDspParams,
    tail: Option<TailPlayback>,
    noise_seed: u32,
}

impl SharedDspState {
    fn new() -> Self {
        Self {
            ring: vec![[0.0, 0.0]; RING_CAP_FRAMES],
            write_idx: 0,
            filled_frames: 0,
            total_pushed: 0,
            outro: MixDspParams::default(),
            tail: None,
            noise_seed: 0x1357_2468,
        }
    }

    fn push_frame(&mut self, lr: [f32; 2]) {
        self.ring[self.write_idx] = lr;
        self.write_idx = (self.write_idx + 1) % RING_CAP_FRAMES;
        self.total_pushed += 1;
        if self.filled_frames < RING_CAP_FRAMES {
            self.filled_frames += 1;
        }
    }

    fn read_since(&self, cursor: &mut u64, max_frames: usize) -> Vec<[f32; 2]> {
        if *cursor == 0 || self.total_pushed.saturating_sub(*cursor) > RING_CAP_FRAMES as u64 {
            *cursor = self.total_pushed.saturating_sub(max_frames as u64);
        }
        let avail = (self.total_pushed - *cursor) as usize;
        let count = avail.min(max_frames).min(self.filled_frames);
        let mut out = Vec::with_capacity(count);
        for k in 0..count {
            let idx = ((*cursor as usize) + k) % RING_CAP_FRAMES;
            out.push(self.ring[idx]);
        }
        *cursor += count as u64;
        out
    }

    fn snapshot_recent(&self, max_frames: usize) -> Vec<[f32; 2]> {
        let count = max_frames.min(self.filled_frames);
        let mut out = Vec::with_capacity(count);
        if count == 0 {
            return out;
        }
        let start = (self.write_idx + RING_CAP_FRAMES - count) % RING_CAP_FRAMES;
        if start + count <= RING_CAP_FRAMES {
            out.extend_from_slice(&self.ring[start..start + count]);
        } else {
            let first = RING_CAP_FRAMES - start;
            out.extend_from_slice(&self.ring[start..RING_CAP_FRAMES]);
            out.extend_from_slice(&self.ring[0..(count - first)]);
        }
        out
    }
}

/// 2nd-order stereo Biquad filter (Low-Pass / High-Pass)
#[derive(Debug, Clone)]
pub struct StereoBiquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: [f32; 2],
    x2: [f32; 2],
    y1: [f32; 2],
    y2: [f32; 2],
}

impl Default for StereoBiquad {
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            x1: [0.0; 2],
            x2: [0.0; 2],
            y1: [0.0; 2],
            y2: [0.0; 2],
        }
    }
}

impl StereoBiquad {
    pub fn set_lowpass(&mut self, cutoff_hz: f32, q: f32) {
        let fc = cutoff_hz.clamp(40.0, DSP_SAMPLE_RATE * 0.45);
        let w0 = 2.0 * PI * fc / DSP_SAMPLE_RATE;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.5));
        let a0 = 1.0 + alpha;
        self.b0 = ((1.0 - cos_w0) * 0.5) / a0;
        self.b1 = (1.0 - cos_w0) / a0;
        self.b2 = self.b0;
        self.a1 = (-2.0 * cos_w0) / a0;
        self.a2 = (1.0 - alpha) / a0;
    }

    pub fn set_highpass(&mut self, cutoff_hz: f32, q: f32) {
        let fc = cutoff_hz.clamp(25.0, DSP_SAMPLE_RATE * 0.45);
        let w0 = 2.0 * PI * fc / DSP_SAMPLE_RATE;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.5));
        let a0 = 1.0 + alpha;
        self.b0 = ((1.0 + cos_w0) * 0.5) / a0;
        self.b1 = -(1.0 + cos_w0) / a0;
        self.b2 = self.b0;
        self.a1 = (-2.0 * cos_w0) / a0;
        self.a2 = (1.0 - alpha) / a0;
    }

    #[inline]
    pub fn process(&mut self, input: [f32; 2]) -> [f32; 2] {
        let mut out = [0.0; 2];
        for c in 0..2 {
            let y = self.b0 * input[c]
                + self.b1 * self.x1[c]
                + self.b2 * self.x2[c]
                - self.a1 * self.y1[c]
                - self.a2 * self.y2[c];
            self.x2[c] = self.x1[c];
            self.x1[c] = input[c];
            self.y2[c] = self.y1[c];
            self.y1[c] = y;
            out[c] = y;
        }
        out
    }
}

/// Stereo BPM-synced Delay / Echo + Schroeder Comb-Allpass Reverb processor
struct EffectsProcessor {
    delay_buf: Vec<[f32; 2]>,
    delay_pos: usize,
    comb_bufs: [Vec<[f32; 2]>; 4],
    comb_pos: [usize; 4],
    comb_lp: [[f32; 2]; 4],
    ap_bufs: [Vec<[f32; 2]>; 2],
    ap_pos: [usize; 2],
    eq_hp: StereoBiquad,
    fx_filter: StereoBiquad,
    noise_bp: StereoBiquad,
    last_coeff_tick: u32,
}

impl EffectsProcessor {
    fn new() -> Self {
        let sr = DSP_SAMPLE_RATE as usize;
        Self {
            delay_buf: vec![[0.0, 0.0]; sr * 2],
            delay_pos: 0,
            comb_bufs: [
                vec![[0.0, 0.0]; 1426],
                vec![[0.0, 0.0]; 1781],
                vec![[0.0, 0.0]; 1973],
                vec![[0.0, 0.0]; 2098],
            ],
            comb_pos: [0; 4],
            comb_lp: [[0.0; 2]; 4],
            ap_bufs: [vec![[0.0, 0.0]; 240], vec![[0.0, 0.0]; 82]],
            ap_pos: [0; 2],
            eq_hp: StereoBiquad::default(),
            fx_filter: StereoBiquad::default(),
            noise_bp: StereoBiquad::default(),
            last_coeff_tick: 999,
        }
    }

    fn process_reverb(&mut self, input: [f32; 2]) -> [f32; 2] {
        let feedbacks = [0.76_f32, 0.78, 0.80, 0.81];
        let mut sum = [0.0_f32; 2];
        for i in 0..4 {
            let pos = self.comb_pos[i];
            let delayed = self.comb_bufs[i][pos];
            for c in 0..2 {
                self.comb_lp[i][c] = delayed[c] * 0.72 + self.comb_lp[i][c] * 0.28;
                self.comb_bufs[i][pos][c] = input[c] * 0.35 + self.comb_lp[i][c] * feedbacks[i];
                sum[c] += delayed[c];
            }
            self.comb_pos[i] = (pos + 1) % self.comb_bufs[i].len();
        }
        let mut out = [sum[0] * 0.32, sum[1] * 0.32];
        for a in 0..2 {
            let pos = self.ap_pos[a];
            let buf_val = self.ap_bufs[a][pos];
            for c in 0..2 {
                let vn = out[c] + buf_val[c] * 0.5;
                self.ap_bufs[a][pos][c] = vn;
                out[c] = buf_val[c] - vn * 0.5;
            }
            self.ap_pos[a] = (pos + 1) % self.ap_bufs[a].len();
        }
        out
    }

    fn process_delay(&mut self, input: [f32; 2], delay_frames: usize, feedback: f32) -> [f32; 2] {
        let len = self.delay_buf.len();
        let d = delay_frames.clamp(480, len - 1);
        let read_idx = (self.delay_pos + len - d) % len;
        let tap = self.delay_buf[read_idx];
        // Cross-feedback for subtle stereo ping-pong bounce
        self.delay_buf[self.delay_pos] = [
            (input[0] + tap[1] * feedback).clamp(-1.5, 1.5),
            (input[1] + tap[0] * feedback).clamp(-1.5, 1.5),
        ];
        self.delay_pos = (self.delay_pos + 1) % len;
        tap
    }
}

pub fn echo_beat_multiplier(fx_effect: &str) -> Option<(f32, f32)> {
    match fx_effect {
        "Эхо ½" | "Дилей ½" => Some((0.5, 0.52)),
        "Эхо ¾" | "Дилей ¾" => Some((0.75, 0.54)),
        "Эхо 1" => Some((1.0, 0.50)),
        _ => None,
    }
}

pub fn loop_beats_count(loop_mode: &str) -> Option<(f32, bool)> {
    match loop_mode {
        "Луп 1 доля" => Some((1.0, false)),
        "Луп 2 доли" => Some((2.0, false)),
        "Луп 4 доли" => Some((4.0, false)),
        "Луп 8 долей" => Some((8.0, false)),
        "Сокращение вдвое" => Some((4.0, true)),
        _ => None,
    }
}

#[derive(Clone)]
pub struct MixDspEngine {
    shared: Arc<Mutex<SharedDspState>>,
    capture_stop: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    render_stop: Arc<AtomicBool>,
}

impl Drop for MixDspEngine {
    fn drop(&mut self) {
        self.render_stop.store(true, Ordering::Relaxed);
        if let Ok(mut g) = self.capture_stop.lock() {
            if let Some(flag) = g.take() {
                flag.store(true, Ordering::Relaxed);
            }
        }
    }
}

impl MixDspEngine {
    pub fn start() -> Self {
        let shared = Arc::new(Mutex::new(SharedDspState::new()));
        let render_stop = Arc::new(AtomicBool::new(false));
        let capture_stop = Arc::new(Mutex::new(None));

        #[cfg(windows)]
        {
            let sh = shared.clone();
            let stop = render_stop.clone();
            let _ = std::thread::Builder::new()
                .name("mix-dsp-render".into())
                .spawn(move || {
                    let _ = run_render_thread(sh, stop);
                });
        }

        Self {
            shared,
            capture_stop,
            render_stop,
        }
    }

    pub fn attach_soloist_pid(&self, pid: u32) {
        #[cfg(windows)]
        {
            if let Ok(mut guard) = self.capture_stop.lock() {
                if let Some(prev) = guard.take() {
                    prev.store(true, Ordering::Relaxed);
                }
                let flag = Arc::new(AtomicBool::new(false));
                *guard = Some(flag.clone());
                let sh = self.shared.clone();
                let _ = std::thread::Builder::new()
                    .name("mix-dsp-capture".into())
                    .spawn(move || {
                        let _ = run_capture_thread(pid, sh, flag);
                    });
            }
        }
        #[cfg(not(windows))]
        let _ = pid;
    }

    pub fn update_outro(&self, params: MixDspParams) {
        if let Ok(mut g) = self.shared.lock() {
            g.outro = params;
        }
    }

    pub fn clear_fx(&self) {
        if let Ok(mut g) = self.shared.lock() {
            g.outro.active_outro = false;
            g.tail = None;
        }
    }

    pub fn notify_track_b_started(&self) {
        if let Ok(mut g) = self.shared.lock() {
            if let Some(tail) = &mut g.tail {
                tail.waiting_for_b = false;
            }
        }
    }

    pub fn trigger_overlap_tail(&self, duration_secs: f32, params: &MixDspParams) {
        let total_frames = ((duration_secs.clamp(2.0, 14.0)) * DSP_SAMPLE_RATE) as usize;
        let beat_frames = ((60.0 / (params.bpm.max(60) as f32)) * DSP_SAMPLE_RATE).max(4800.0);
        let loop_cfg = loop_beats_count(&params.loop_mode);
        // Always ensure at least a smooth 4-beat hold buffer in case Track B buffers briefly
        let fallback_beat_frames = ((4.0 * beat_frames) as usize).max(24_000);
        let loop_base_frames = loop_cfg
            .map(|(beats, _)| ((beats * beat_frames) as usize).max(4800))
            .or(Some(fallback_beat_frames));
        let halving_loop = loop_cfg.is_some_and(|(_, h)| h);

        if let Ok(mut g) = self.shared.lock() {
            let need_frames = loop_base_frames
                .map(|b| (b + 2400).min(RING_CAP_FRAMES))
                .unwrap_or_else(|| total_frames.min(RING_CAP_FRAMES));
            let mut snap = g.snapshot_recent(need_frames);
            if snap.is_empty() {
                return;
            }
            // Apply 12ms de-click envelope at splice ends
            let fade_n = 576.min(snap.len() / 4);
            for i in 0..fade_n {
                let k = i as f32 / fade_n.max(1) as f32;
                snap[i][0] *= k;
                snap[i][1] *= k;
                let end_i = snap.len() - 1 - i;
                snap[end_i][0] *= k;
                snap[end_i][1] *= k;
            }

            g.outro.active_outro = false;
            g.tail = Some(TailPlayback {
                samples: snap,
                loop_base_frames,
                halving_loop,
                read_pos: 0.0,
                waiting_for_b: true,
                wait_frames: 0,
                elapsed_frames: 0,
                total_frames,
                bpm: params.bpm,
                master_vol: params.master_vol,
                eq_mode: params.eq_mode.clone(),
                filter_mode: params.filter_mode.clone(),
                fx_effect: params.fx_effect.clone(),
            });
        }
    }
}

#[cfg(windows)]
fn run_capture_thread(
    pid: u32,
    shared: Arc<Mutex<SharedDspState>>,
    stop: Arc<AtomicBool>,
) -> Result<(), String> {
    use wasapi::{initialize_mta, AudioClient, Direction, SampleType, StreamMode, WaveFormat};

    let _ = initialize_mta();
    let desired = WaveFormat::new(32, 32, SampleType::Float, DSP_SAMPLE_RATE as usize, 2, None);
    let mut client = AudioClient::new_application_loopback_client(pid, true)
        .map_err(|e| format!("loopback init: {e}"))?;
    let mode = StreamMode::EventsShared {
        autoconvert: true,
        buffer_duration_hns: 0,
    };
    client
        .initialize_client(&desired, Direction::Capture, mode, None)
        .map_err(|e| format!("capture initialize_client: {e}"))?;

    let h_event = client.set_get_eventhandle().map_err(|e| e.to_string())?;
    let capture = client.get_audiocaptureclient().map_err(|e| e.to_string())?;
    client.start_stream().map_err(|e| e.to_string())?;

    let mut byte_queue: VecDeque<u8> = VecDeque::with_capacity(48000 * 8);
    while !stop.load(Ordering::Relaxed) {
        let frames = capture.get_next_packet_size().ok().flatten().unwrap_or(0);
        if frames > 0 {
            let _ = capture.read_from_device_to_deque(&mut byte_queue);
            if let Ok(mut g) = shared.lock() {
                while byte_queue.len() >= 8 {
                    let mut b = [0u8; 8];
                    for slot in &mut b {
                        *slot = byte_queue.pop_front().unwrap_or(0);
                    }
                    let l = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                    let r = f32::from_le_bytes([b[4], b[5], b[6], b[7]]);
                    g.push_frame([l, r]);
                }
            }
        }
        if h_event.wait_for_event(500).is_err() && stop.load(Ordering::Relaxed) {
            break;
        }
    }
    let _ = client.stop_stream();
    Ok(())
}

#[cfg(windows)]
fn run_render_thread(
    shared: Arc<Mutex<SharedDspState>>,
    stop: Arc<AtomicBool>,
) -> Result<(), String> {
    use wasapi::{
        initialize_mta, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat,
    };

    let _ = initialize_mta();
    let enumerator = DeviceEnumerator::new().map_err(|e| e.to_string())?;
    let device = enumerator
        .get_default_device(Direction::Render)
        .map_err(|e| e.to_string())?;
    let mut client = device.get_iaudioclient().map_err(|e| e.to_string())?;
    let desired = WaveFormat::new(32, 32, SampleType::Float, DSP_SAMPLE_RATE as usize, 2, None);
    let (def_period, _) = client.get_device_period().map_err(|e| e.to_string())?;
    let mode = StreamMode::EventsShared {
        autoconvert: true,
        buffer_duration_hns: def_period,
    };
    client
        .initialize_client(&desired, Direction::Render, mode, None)
        .map_err(|e| e.to_string())?;

    let h_event = client.set_get_eventhandle().map_err(|e| e.to_string())?;
    let render = client.get_audiorenderclient().map_err(|e| e.to_string())?;

    let init_frames = client.get_available_space_in_frames().unwrap_or(480) as usize;
    let silence = vec![0u8; init_frames * 8];
    let _ = render.write_to_device(&silence, None);
    client.start_stream().map_err(|e| e.to_string())?;

    let mut fx = EffectsProcessor::new();
    let mut read_cursor: u64 = 0;
    let mut out_bytes: Vec<u8> = Vec::new();

    while !stop.load(Ordering::Relaxed) {
        if h_event.wait_for_event(1000).is_err() {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            continue;
        }
        let avail = client.get_available_space_in_frames().unwrap_or(0) as usize;
        if avail == 0 {
            continue;
        }
        out_bytes.resize(avail * 8, 0);

        let mut frame_buf = vec![[0.0_f32; 2]; avail];
        let mut active_now = false;

        if let Ok(mut g) = shared.lock() {
            let mut seed = g.noise_seed;
            let mut next_noise = || -> f32 {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                ((seed as f32) / (u32::MAX as f32)) * 2.0 - 1.0
            };

            if g.outro.active_outro {
                active_now = true;
                let p = g.outro.clone();
                let u = p.progress_u.clamp(0.0, 1.0);
                let tick_bucket = (u * 64.0) as u32;
                if tick_bucket != fx.last_coeff_tick {
                    fx.last_coeff_tick = tick_bucket;
                    fx.noise_bp.set_lowpass(450.0 + u * 4800.0, 1.6);
                }
                // Grab contiguous unread captured frames for additive FX (Echo, Delay, Reverb, Noise)
                let src = g.read_since(&mut read_cursor, avail);
                let beat_frames = (60.0 / (p.bpm.max(60) as f32)) * DSP_SAMPLE_RATE;

                for (i, dst) in frame_buf.iter_mut().enumerate() {
                    let s = src.get(i).copied().unwrap_or([0.0, 0.0]);
                    let mut wet = [0.0_f32; 2];

                    if let Some((mult, fb)) = echo_beat_multiplier(&p.fx_effect) {
                        let d_frames = (beat_frames * mult) as usize;
                        let tap = fx.process_delay(s, d_frames, fb);
                        let send = (u * 0.58).clamp(0.0, 0.58);
                        wet[0] += tap[0] * send;
                        wet[1] += tap[1] * send;
                    } else if p.fx_effect == "Реверберация" {
                        let rev = fx.process_reverb(s);
                        let send = (u * 0.65).clamp(0.0, 0.65);
                        wet[0] += rev[0] * send;
                        wet[1] += rev[1] * send;
                    } else if p.fx_effect == "Шум + затухание" {
                        let ns = fx.noise_bp.process([next_noise(), next_noise()]);
                        let gain = (u * 0.09) * p.master_vol;
                        wet[0] += ns[0] * gain;
                        wet[1] += ns[1] * gain;
                    }
                    dst[0] = (wet[0]).clamp(-0.92, 0.92);
                    dst[1] = (wet[1]).clamp(-0.92, 0.92);
                }
            }

            if let Some(tail) = &mut g.tail {
                active_now = true;
                let t_total = tail.total_frames.max(1);
                if tail.waiting_for_b {
                    tail.wait_frames += avail;
                    if tail.wait_frames >= (DSP_SAMPLE_RATE as usize) * 3 {
                        tail.waiting_for_b = false;
                    }
                }
                let u = if tail.waiting_for_b {
                    0.0
                } else {
                    (tail.elapsed_frames as f32 / t_total as f32).clamp(0.0, 1.0)
                };
                let tick_bucket = (u * 64.0) as u32;
                if tick_bucket != fx.last_coeff_tick {
                    fx.last_coeff_tick = tick_bucket;
                    let eq_hz = match tail.eq_mode.as_str() {
                        "Резкий срез баса" => 310.0,
                        "Замена баса в начале" => 280.0,
                        "Замена баса в центре" => {
                            if u >= 0.25 { 280.0 } else { 30.0 }
                        }
                        "Плавный срез баса" | "Трёхполосное затухание" => 35.0 + u * 320.0,
                        _ => 28.0,
                    };
                    fx.eq_hp.set_highpass(eq_hz, 0.85);

                    match tail.filter_mode.as_str() {
                        "Выход через НЧ-фильтр" | "Вход и выход НЧ" => {
                            let fc = 14_000.0 * (0.025_f32).powf(u);
                            fx.fx_filter.set_lowpass(fc, 1.35);
                        }
                        "Выход через ВЧ-фильтр" | "Вход и выход ВЧ" => {
                            let fc = 35.0 * (95.0_f32).powf(u);
                            fx.fx_filter.set_highpass(fc, 1.35);
                        }
                        _ => fx.fx_filter.set_lowpass(19_000.0, 0.707),
                    }
                }

                let beat_frames = (60.0 / (tail.bpm.max(60) as f32)) * DSP_SAMPLE_RATE;
                let samples_len = tail.samples.len().max(1);
                let _ = tail.master_vol;

                for dst in frame_buf.iter_mut() {
                    let frac_u = if tail.waiting_for_b {
                        0.0
                    } else {
                        (tail.elapsed_frames as f32 / t_total as f32).clamp(0.0, 1.0)
                    };
                    // Unity envelope from captured 100% Track A (never double-multiplied by master_vol!)
                    let fade_env = (1.0 - frac_u).powf(1.15);

                    let mut sig = if let Some(base_loop) = tail.loop_base_frames {
                        let effective_len = if tail.halving_loop && !tail.waiting_for_b {
                            if frac_u < 0.35 {
                                base_loop
                            } else if frac_u < 0.65 {
                                (base_loop / 2).max(2400)
                            } else if frac_u < 0.85 {
                                (base_loop / 4).max(1600)
                            } else {
                                (base_loop / 8).max(1200)
                            }
                        } else {
                            base_loop
                        }
                        .min(samples_len);
                        let idx = (tail.read_pos as usize) % effective_len;
                        let start_idx = samples_len.saturating_sub(effective_len);
                        tail.read_pos = (tail.read_pos + 1.0) % (effective_len as f32);
                        tail.samples[start_idx + idx]
                    } else if tail.elapsed_frames < tail.samples.len() {
                        tail.samples[tail.elapsed_frames]
                    } else {
                        [0.0, 0.0]
                    };

                    if tail.eq_mode != "Нет" && !tail.waiting_for_b {
                        sig = fx.eq_hp.process(sig);
                    }
                    if tail.filter_mode != "Нет" && !tail.waiting_for_b {
                        sig = fx.fx_filter.process(sig);
                    }

                    let mut combined = [sig[0] * fade_env, sig[1] * fade_env];

                    if let Some((mult, fb)) = echo_beat_multiplier(&tail.fx_effect) {
                        let d_frames = (beat_frames * mult) as usize;
                        let tap = fx.process_delay(combined, d_frames, fb);
                        combined[0] += tap[0] * 0.52;
                        combined[1] += tap[1] * 0.52;
                    } else if tail.fx_effect == "Реверберация" {
                        let rev = fx.process_reverb(combined);
                        combined[0] += rev[0] * 0.60;
                        combined[1] += rev[1] * 0.60;
                    }

                    dst[0] = (dst[0] + combined[0]).tanh();
                    dst[1] = (dst[1] + combined[1]).tanh();
                    if !tail.waiting_for_b {
                        tail.elapsed_frames += 1;
                    }
                }

                if tail.elapsed_frames >= tail.total_frames {
                    g.tail = None;
                }
            }
            g.noise_seed = seed;
        }

        if !active_now {
            out_bytes.fill(0);
        } else {
            for (i, [l, r]) in frame_buf.iter().enumerate() {
                let lb = (l.clamp(-0.95, 0.95)).to_le_bytes();
                let rb = (r.clamp(-0.95, 0.95)).to_le_bytes();
                let off = i * 8;
                out_bytes[off..off + 4].copy_from_slice(&lb);
                out_bytes[off + 4..off + 8].copy_from_slice(&rb);
            }
        }
        let _ = render.write_to_device(&out_bytes, None);
    }

    let _ = client.stop_stream();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biquad_lowpass_attenuates_high_freq() {
        let mut lp = StereoBiquad::default();
        lp.set_lowpass(250.0, 0.707);
        let mut max_out = 0.0_f32;
        for n in 0..2000 {
            let t = n as f32 / DSP_SAMPLE_RATE;
            let s = (2.0 * PI * 8000.0 * t).sin();
            let y = lp.process([s, s]);
            if n > 500 {
                max_out = max_out.max(y[0].abs());
            }
        }
        assert!(max_out < 0.05, "expected 8kHz attenuated below 0.05, got {max_out}");
    }

    #[test]
    fn echo_and_loop_parsers_match_presets() {
        assert_eq!(echo_beat_multiplier("Эхо ½").unwrap().0, 0.5);
        assert_eq!(loop_beats_count("Сокращение вдвое"), Some((4.0, true)));
        assert_eq!(loop_beats_count("Луп 4 доли"), Some((4.0, false)));
    }
}
