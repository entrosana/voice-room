//! The app's hands on the sound that WebRTC handles by itself, through four small functions added to
//! LiveKit's glue code (vendor/webrtc-sys, VENDOR.md):
//!
//!  - the "Strong" noise filter: RNNoise on what the microphone sends, as in the web app (there the
//!    same network runs as WebAssembly). It works on WebRTC's own 10 ms pieces, after echo cancellation
//!    and gain control; WebRTC's own noise filter is off while Strong is on, so the two don't work on
//!    the same sound.
//!  - the volume: how loud the others are on this device, 0 to 2 (the slider's 50 % is 1). Up to 1
//!    WebRTC turns each voice down; above it the mix that is about to be played is boosted here, under
//!    a limiter (`limiter.rs`, since 0.6.10).
//!  - a look at your own microphone's sound as it is sent, for the ring around your own avatar and
//!    for the whistle test.
//!  - the bitrate the microphone is sent at, changed during a call (the mic quality, and its step
//!    down on a weak connection).
//!
//! WebRTC's processing runs at 48 kHz for most microphones, but at the microphone's own rate when that
//! is lower: 16 kHz (a Bluetooth headset in hands-free mode; Windows' own echo canceller, which 0.4.0
//! still let WebRTC pick), 8 or 32 kHz. RNNoise and the ring both want 48 kHz, as a browser always
//! gives the web app. So a slower piece is brought up to 48 kHz for the look, and for Strong it is
//! filtered there and brought back down (`Resampler`).
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Mutex,
    },
    time::Instant,
};

use nnnoiseless::DenoiseState;

use crate::limiter::{Limiter, Stats};

type Hook = unsafe extern "C" fn(*mut f32, usize, i32);
type PlayoutHook = unsafe extern "C" fn(*const *mut f32, usize, usize, i32);

extern "C" {
    fn voiceroom_set_capture_hook(hook: Option<Hook>);
    fn voiceroom_set_playout_hook(hook: Option<PlayoutHook>);
    fn voiceroom_set_playout_volume(gain: f64);
    fn voiceroom_set_send_bitrate(bits_per_second: i32) -> i32;
    fn voiceroom_set_noise_suppression(on: i32) -> i32;
    fn voiceroom_keep_capture_config() -> i32;
    fn voiceroom_capture_config() -> i32;
    fn voiceroom_raw_mic_state() -> i32;
    fn voiceroom_raw_mic_detail(buf: *mut u8, len: usize) -> usize;
}

/// How the microphone is recorded (Windows: `vendor/webrtc-sys/src/voiceroom_raw_mic.cpp`): raw, as a
/// browser records it, or the normal way with the device's own effects on it. None before the first
/// recording, and on other systems.
pub fn raw_mic_line() -> Option<String> {
    let state = unsafe { voiceroom_raw_mic_state() };
    let mut buf = [0u8; 160];
    let n = unsafe { voiceroom_raw_mic_detail(buf.as_mut_ptr(), buf.len()) }.min(buf.len() - 1);
    let detail = String::from_utf8_lossy(&buf[..n]).into_owned();
    match state {
        1 => Some("the microphone is recorded raw, as a browser records it: the device's own effects (Windows' audio enhancements, a laptop microphone's noise filter) are skipped".to_string()),
        2 => Some("the microphone is recorded the normal way: it offers no raw mode, so Windows' audio enhancements stay on it (a device's own noise filter can take a whistle out)".to_string()),
        3 => Some(format!("raw recording was refused ({detail}): the microphone is recorded the normal way, with Windows' audio enhancements on it")),
        4 => Some(format!("raw recording stopped with an error ({detail})")),
        _ => None,
    }
}

/// How many of the newest samples are kept for the rings and the whistle look (about 170 ms: the
/// whistle look's 1024 samples, and what a browser would still be playing of sound that came in a bunch).
pub const KEEP: usize = 8192;

/// The rate RNNoise and the rings work at, and one 10 ms piece of it.
const RATE: i32 = 48_000;
const PIECE: usize = DenoiseState::FRAME_SIZE;

/// The furthest the playing may run behind the newest sample (120 ms): sound that came later than that
/// after the sound before is a hole, not a bunch.
const MAX_BEHIND: f64 = 0.120 * RATE as f64;

/// The newest samples of one sound, in time order when read.
///
/// Sound arrives here in pieces of 10 ms, all at once. A browser's analyser does not see it that way:
/// the page's sound engine plays each piece out over the next 10 ms (128 samples at a time), and a look
/// at the analyser gets the 256 samples up to where the playing has got. So two looks 33 ms apart see
/// the sound 33 ms apart, whichever way the pieces fell. Looking only at the pieces' edges instead
/// (as 0.4.0 did) shows a steady voice from the same few spots of its wave every time: its ring stood
/// almost still where the page's shimmers, and some bars sat a fifth lower (measured on the bench).
/// `newest_at` follows the playing to the sample (finer than a browser's 128: owner, 2026-11-23, «can
/// you make it sample even faster ?»).
///
/// The playing: a piece starts playing when it arrives, if the sound before it has been played by
/// then, as it has when the pieces come 10 ms apart (the bench; WebRTC's own pace). Where they come a
/// few at a time (0.5.0 took only the last of such a bunch and then stood still until the next), the
/// playing goes on through the bunch at the sound's own speed, as a browser's does: it may run behind
/// the newest sample by as much as the pauses between the last pieces were long, and no more.
pub struct Tail {
    samples: [f32; KEEP],
    at: usize,
    /// How many samples ever arrived.
    total: u64,
    pub last: Instant,
    /// How many samples the newest piece had.
    piece: usize,
    /// The playing: at `play_at` it had got to the sample `played` (counted as `total`).
    played: f64,
    play_at: Instant,
    /// The pauses before the last pieces, in samples.
    pauses: [f32; 32],
    pause_at: usize,
}

impl Tail {
    pub fn new() -> Self {
        let now = Instant::now();
        Tail { samples: [0.0; KEEP], at: 0, total: 0, last: now, piece: 0, played: 0.0, play_at: now, pauses: [0.0; 32], pause_at: 0 }
    }

    pub fn push(&mut self, s: f32) {
        self.samples[self.at] = s;
        self.at = (self.at + 1) % KEEP;
        self.total += 1;
    }

    /// Where the playing has got at `now`: never past the sound that is there.
    fn playing(&self, now: Instant) -> f64 {
        (self.played + now.saturating_duration_since(self.play_at).as_secs_f64() * RATE as f64).min(self.total as f64)
    }

    /// One piece of sound as it arrives (10 ms at 48 kHz). Returns how long after the piece before it
    /// came (None for the first).
    pub fn push_piece(&mut self, piece: impl ExactSizeIterator<Item = f32>) -> Option<std::time::Duration> {
        self.push_piece_at(piece, Instant::now())
    }

    fn push_piece_at(&mut self, piece: impl ExactSizeIterator<Item = f32>, now: Instant) -> Option<std::time::Duration> {
        let first = self.total == 0;
        let got_to = self.playing(now);
        let after = now.saturating_duration_since(self.last);
        self.piece = piece.len().min(KEEP / 4);
        for s in piece {
            self.push(s);
        }
        self.last = now;
        if !first {
            self.pauses[self.pause_at] = (after.as_secs_f64() * RATE as f64).min(MAX_BEHIND) as f32;
            self.pause_at = (self.pause_at + 1) % self.pauses.len();
        }
        // how far behind the newest sample the playing may be: this piece, or as much as came in one go lately
        let room = self.pauses.iter().fold(self.piece as f32, |a, b| a.max(*b)) as f64;
        self.played = got_to.max(self.total as f64 - room);
        self.play_at = now;
        (!first).then_some(after)
    }

    /// The `N` samples up to `back` samples before the newest one, oldest first.
    fn upto<const N: usize>(&self, back: usize) -> [f32; N] {
        let back = back.min(KEEP - N);
        let mut out = [0.0; N];
        for (i, o) in out.iter_mut().enumerate() {
            *o = self.samples[(self.at + 2 * KEEP - back - N + i) % KEEP];
        }
        out
    }

    /// The newest `N` samples, oldest first.
    #[cfg(test)]
    pub fn newest<const N: usize>(&self) -> [f32; N] {
        self.upto(0)
    }

    /// The `N` samples up to where the playing has got at `now`: what a browser's analyser holds at that
    /// moment. With them, which sample that is (counted from the first that ever arrived): two looks
    /// with the same number saw the same sound.
    pub fn newest_at<const N: usize>(&self, now: Instant) -> ([f32; N], u64) {
        let back = (self.total as f64 - self.playing(now)).ceil() as usize;
        (self.upto(back), self.total - back.min(self.total as usize) as u64)
    }

    pub fn fresh(&self) -> bool {
        self.last.elapsed().as_millis() < 250
    }
}

/// How a sound arrived over a stay in a room: in how many pieces, and how evenly. For the log: the rings
/// are made for pieces of 10 ms that come 10 ms apart, as WebRTC hands them over on the bench; what a
/// tester's computer does is only known from this.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Flow {
    pub pieces: u64,
    /// The longest pause between two pieces, in ms.
    pub longest_ms: f32,
    /// Pieces that came less than 2 ms after the one before: several at once.
    pub bunched: u64,
    /// Pieces that came more than 25 ms after the one before: a hole.
    pub late: u64,
}

impl Flow {
    const NONE: Flow = Flow { pieces: 0, longest_ms: 0.0, bunched: 0, late: 0 };

    fn note(&mut self, after: Option<std::time::Duration>) {
        self.pieces += 1;
        if let Some(after) = after {
            let ms = after.as_secs_f32() * 1000.0;
            self.longest_ms = self.longest_ms.max(ms);
            self.bunched += (ms < 2.0) as u64;
            self.late += (ms > 25.0) as u64;
        }
    }

    /// For the log; None when nothing arrived.
    pub fn line(&self, whose: &str) -> Option<String> {
        (self.pieces > 0).then(|| {
            format!(
                "{whose} sound arrived in {} pieces: {} of them at once with the one before, {} after a hole of more than 25 ms, the longest pause {:.0} ms",
                self.pieces, self.bunched, self.late, self.longest_ms
            )
        })
    }
}

static OWN_FLOW: Mutex<Flow> = Mutex::new(Flow::NONE);
static OTHERS_FLOW: Mutex<Flow> = Mutex::new(Flow::NONE);

/// A piece of someone else's sound arrived, `after` the one before from the same person.
pub fn note_other(after: Option<std::time::Duration>) {
    if let Ok(mut f) = OTHERS_FLOW.try_lock() {
        f.note(after);
    }
}

/// How your own microphone's sound and the others' arrived since `flow_reset`.
pub fn flows() -> (Flow, Flow) {
    (OWN_FLOW.lock().map(|f| *f).unwrap_or_default(), OTHERS_FLOW.lock().map(|f| *f).unwrap_or_default())
}

/// A stay in a room begins: the count starts again.
pub fn flow_reset() {
    for flow in [&OWN_FLOW, &OTHERS_FLOW] {
        if let Ok(mut f) = flow.lock() {
            *f = Flow::NONE;
        }
    }
}

/// Changes a sound's rate by `l / m` (16 kHz to 48: 3 / 1; back: 1 / 3; 32 kHz to 48: 3 / 2), piece
/// by piece, with a low-pass between the two rates so that nothing folds over: a windowed sinc that
/// reaches 24 samples of the slower rate to either side. It is flat up to 0.85 of the slower rate's
/// half (6.8 kHz for 16 kHz), 26 dB down at that half and more than 80 dB down from 1.05 of it on.
/// The sound comes out 24 samples of the slower rate later (1.5 ms at 16 kHz).
struct Resampler {
    l: usize,
    m: usize,
    /// The low-pass, split by where an output sample falls between two input samples:
    /// `phases[p][j]` weighs the input sample `j` before the newest one that counts.
    phases: Vec<Vec<f32>>,
    /// The newest input samples of the pieces before: the filter reaches back over them.
    hist: Vec<f32>,
}

/// Samples of the slower rate the low-pass reaches to either side.
const REACH: usize = 24;

impl Resampler {
    fn new(l: usize, m: usize) -> Self {
        use std::f64::consts::PI;
        let ratio = l.max(m);
        let half = REACH * ratio;
        let cutoff = 0.94 * 0.5 / ratio as f64; // in cycles per sample of the common rate (l times the input's)
        let bessel = |x: f64| {
            // the modified Bessel function of order 0, for the Kaiser window
            let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
            while term > 1e-12 * sum {
                term *= (x / 2.0 / k) * (x / 2.0 / k);
                sum += term;
                k += 1.0;
            }
            sum
        };
        let beta = 8.0;
        let taps: Vec<f64> = (0..=2 * half)
            .map(|i| {
                let x = i as f64 - half as f64;
                let sinc = if x == 0.0 { 2.0 * cutoff } else { (2.0 * PI * cutoff * x).sin() / (PI * x) };
                let window = bessel(beta * (1.0 - (x / half as f64).powi(2)).max(0.0).sqrt()) / bessel(beta);
                sinc * window * l as f64
            })
            .collect();
        let phases = (0..l).map(|p| taps.iter().skip(p).step_by(l).map(|t| *t as f32).collect()).collect();
        Resampler { l, m, phases, hist: vec![0.0; 2 * half / l + 1] }
    }

    /// `input` at the one rate into `out` at the other; `out.len()` must be `input.len() * l / m`.
    fn run(&mut self, input: &[f32], out: &mut [f32]) {
        debug_assert_eq!(out.len() * self.m, input.len() * self.l);
        let back = self.hist.len();
        for (n, o) in out.iter_mut().enumerate() {
            let q = n * self.m;
            let (newest, phase) = (q / self.l, &self.phases[q % self.l]);
            let mut sum = 0.0f32;
            for (j, tap) in phase.iter().enumerate() {
                // the input sample `j` before `newest`: in this piece, or in what is kept of the ones before
                sum += tap * if j <= newest { input[newest - j] } else { self.hist[back + newest - j] };
            }
            *o = sum;
        }
        if input.len() >= back {
            self.hist.copy_from_slice(&input[input.len() - back..]);
        } else {
            self.hist.rotate_left(input.len());
            self.hist[back - input.len()..].copy_from_slice(input);
        }
    }

    fn clear(&mut self) {
        self.hist.fill(0.0);
    }
}

/// The two ways between a slower rate and 48 kHz.
struct Bridge {
    rate: i32,
    up: Resampler,
    down: Resampler,
}

impl Bridge {
    /// For the rates WebRTC's processing can run at below 48 kHz; None for anything else.
    fn new(rate: i32) -> Option<Bridge> {
        let (l, m) = match rate {
            8_000 => (6, 1),
            16_000 => (3, 1),
            32_000 => (3, 2),
            _ => return None,
        };
        Some(Bridge { rate, up: Resampler::new(l, m), down: Resampler::new(m, l) })
    }
}

struct Capture {
    denoise: Box<DenoiseState<'static>>,
    /// Strong was on for the piece before: the filter's memory is current.
    warm: bool,
    /// The rate the sound engine hands the microphone over at (0: not known yet), told once per change.
    rate: i32,
    bridge: Option<Bridge>,
}

static STRONG: AtomicBool = AtomicBool::new(false);
static CAPTURE: Mutex<Option<Capture>> = Mutex::new(None);
static OWN: Mutex<Option<Tail>> = Mutex::new(None);

/// One 10 ms piece of the microphone through RNNoise, in place. `piece` is in the range of 16-bit
/// numbers, 480 samples at 48 kHz: what RNNoise is made for.
fn denoise(state: &mut DenoiseState<'static>, piece: &mut [f32]) {
    let mut out = [0.0f32; PIECE];
    state.process_frame(&mut out, piece);
    piece.copy_from_slice(&out);
}

impl Capture {
    fn new() -> Self {
        Capture { denoise: DenoiseState::new(), warm: false, rate: 0, bridge: None }
    }

    /// One 10 ms piece of the microphone, as WebRTC is about to send it: Strong filters it in place,
    /// and the app keeps a look at it (at 48 kHz, whatever rate it came at).
    fn take(&mut self, piece: &mut [f32], rate: i32) {
        if rate != self.rate {
            self.rate = rate;
            self.bridge = Bridge::new(rate);
            self.warm = false;
            if let Some(line) = raw_mic_line() {
                log::info!("{line}");
            }
            if rate == RATE {
                log::info!("the microphone's sound comes from the sound engine at 48 kHz");
            } else if self.bridge.is_some() {
                log::info!("the microphone's sound comes from the sound engine at {rate} Hz (a headset in hands-free mode gives no more): the ring and Strong work on it at 48 kHz");
            } else {
                log::warn!("the microphone's sound comes from the sound engine at {rate} Hz, which this app cannot use: no ring from it, Strong does not filter");
            }
        }
        let strong = STRONG.load(Ordering::Relaxed);
        if strong && !self.warm {
            self.denoise = DenoiseState::new(); // a fresh start: nothing of an earlier sound in it
            if let Some(b) = self.bridge.as_mut() {
                b.down.clear();
            }
        }
        self.warm = strong;
        if rate == RATE && piece.len() == PIECE {
            if strong {
                denoise(&mut self.denoise, piece);
            }
            feed_own_f32(piece);
        } else if let Some(b) = self.bridge.as_mut().filter(|b| piece.len() == (b.rate / 100) as usize) {
            let mut wide = [0.0f32; PIECE];
            b.up.run(piece, &mut wide);
            if strong {
                denoise(&mut self.denoise, &mut wide);
                b.down.run(&wide, piece);
            }
            feed_own_f32(&wide);
        }
    }
}

/// Called by WebRTC on its capture thread for every 10 ms of microphone. Never waits for anything.
unsafe extern "C" fn on_capture(samples: *mut f32, frames: usize, rate: i32) {
    if samples.is_null() || frames == 0 {
        return;
    }
    let piece = std::slice::from_raw_parts_mut(samples, frames);
    if let Ok(mut guard) = CAPTURE.try_lock() {
        guard.get_or_insert_with(Capture::new).take(piece, rate);
    }
}

/// Test aid (VOICEROOM_TEST_BUNCH=n): the app's look at the microphone gets its pieces n at a time, as
/// from a computer that does not hand the sound over every 10 ms (what is sent is not touched).
fn bunch() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::env::var("VOICEROOM_TEST_BUNCH").ok().and_then(|v| v.parse().ok()).unwrap_or(1).clamp(1, 20))
}

fn feed_own_f32(piece: &[f32]) {
    static HELD: Mutex<Vec<Vec<f32>>> = Mutex::new(Vec::new());
    let mut pieces = vec![piece.to_vec()];
    if bunch() > 1 {
        let Ok(mut held) = HELD.lock() else { return };
        held.append(&mut pieces);
        if held.len() < bunch() {
            return;
        }
        pieces = std::mem::take(&mut *held);
    }
    if let Ok(mut own) = OWN.try_lock() {
        for piece in &pieces {
            let after = own.get_or_insert_with(Tail::new).push_piece(piece.iter().map(|s| *s / 32768.0));
            if let Ok(mut f) = OWN_FLOW.try_lock() {
                f.note(after);
            }
        }
    }
}

/// The test tone stands in for a microphone (bench): its samples are your own sound.
pub fn feed_own(piece: &[i16]) {
    if let Ok(mut own) = OWN.lock() {
        let after = own.get_or_insert_with(Tail::new).push_piece(piece.iter().map(|s| *s as f32 / 32768.0));
        if let Ok(mut f) = OWN_FLOW.try_lock() {
            f.note(after);
        }
    }
}

/// Your own microphone's newest sound as it is sent, if any arrived in the last moment.
#[cfg(test)]
pub fn own<const N: usize>() -> Option<[f32; N]> {
    let own = OWN.lock().ok()?;
    own.as_ref().filter(|t| t.fresh()).map(|t| t.newest::<N>())
}

/// Your own microphone's sound as it is sent, as a browser's analyser would hold it at `now`, with the
/// number of its last sample (see `Tail::newest_at`: the whistle look needs to know whether it is new).
/// None if none arrived in the last moment.
pub fn own_at<const N: usize>(now: Instant) -> Option<([f32; N], u64)> {
    let own = OWN.lock().ok()?;
    own.as_ref().filter(|t| t.fresh()).map(|t| t.newest_at::<N>(now))
}

/// Hooks the app into the microphone's sound and into what is played. Once, at the start.
pub fn start() {
    unsafe { voiceroom_set_capture_hook(Some(on_capture)) };
    unsafe { voiceroom_set_playout_hook(Some(on_playout)) };
}

/// "Strong" on or off. (WebRTC's own filter is switched by the room, together with this.)
pub fn set_strong(on: bool) {
    if STRONG.swap(on, Ordering::Relaxed) != on {
        log::info!("Strong noise suppression (RNNoise): {}", if on { "on" } else { "off" });
    }
}

/// WebRTC's own noise filter on ("Standard") or off ("Off", and "Strong", where RNNoise filters instead),
/// as the page asks its browser for one or not. Until 0.5.0 the app asked LiveKit, whose switch only
/// reaches a phone's built-in filter: on a computer WebRTC's filter stayed on whatever was chosen.
pub fn set_engine_filter(on: bool) {
    static WAS: Mutex<Option<bool>> = Mutex::new(None);
    unsafe { voiceroom_set_noise_suppression(on as i32) };
    if let Ok(mut was) = WAS.lock() {
        if was.replace(on) != Some(on) {
            log::info!("the sound engine's own noise filter: {}", if on { "on" } else { "off" });
        }
    }
}

/// The microphone's processing is kept as a browser's: WebRTC's voice engine sets its own whenever a
/// track is attached or unmuted (its first gain control above all), and this puts the browser's back.
/// True when it had to. Cheap; called a few times a second during a call.
pub fn keep_engine() -> bool {
    unsafe { voiceroom_keep_capture_config() != 0 }
}

/// What the microphone's processing is set to, for the log.
pub fn engine_line() -> String {
    let bits = unsafe { voiceroom_capture_config() };
    if bits < 0 {
        return "no sound engine yet".to_string();
    }
    let on = |bit: i32| if bits & bit != 0 { "on" } else { "off" };
    format!(
        "in the sound engine: the browser's gain control (adaptive) {}, the fixed one {}, noise filter {}, echo canceller {}, high-pass {}",
        on(1),
        on(2),
        on(4),
        on(8),
        on(16)
    )
}

/// The volume above 50 %: 1 to 2, as the bits of an f32 (1.0 to start with). Read by the playout hook.
static BOOST: AtomicU32 = AtomicU32::new(0x3f80_0000);

/// The volume slider: 0 to 100, where 50 is the sound as it arrives and 100 twice that. Up to 50 %
/// WebRTC turns each voice down. Above it each voice stays as it arrives and the playout hook boosts
/// their mix, under the limiter. Until 0.6.9 WebRTC's volume went up to 2 and cut loud syllables flat.
pub fn set_volume(percent: u32) {
    let gain = percent.min(100) as f32 / 50.0;
    unsafe { voiceroom_set_playout_volume(gain.min(1.0) as f64) };
    BOOST.store(gain.max(1.0).to_bits(), Ordering::Relaxed);
}

/// The most the microphone may be sent at from now on, in bits per second: what the page does with
/// its sender's setParameters. False while no microphone is being sent (or the engine refused).
pub fn set_send_bitrate(bits_per_second: u64) -> bool {
    unsafe { voiceroom_set_send_bitrate(bits_per_second.min(510_000) as i32) > 0 }
}

// ---- what is played: the volume above 50 % and the limiter (limiter.rs), and a test aid that logs once
// a second how loud it is (VOICEROOM_PLAYOUT_LOG=1)

/// The most channels the playout hook takes (WebRTC hands over two on a computer: see `on_playout`).
const MAX_CHANNELS: usize = 8;

struct Playout {
    limiter: Limiter,
    /// The rate and the number of channels the sound to be played comes at (0: not known yet), told once
    /// per change.
    rate: i32,
    channels: usize,
    /// Test aid (VOICEROOM_PLAYOUT_LOG): one second of what was played.
    log: Option<PlayoutLog>,
}

struct PlayoutLog {
    energy: f64,
    samples: u64,
    peak: f32,
    least_gain: f32,
    over_ceiling: usize,
    over_full: usize,
    clamped: usize,
    since: Option<Instant>,
}

impl PlayoutLog {
    fn new() -> Self {
        PlayoutLog { energy: 0.0, samples: 0, peak: 0.0, least_gain: 1.0, over_ceiling: 0, over_full: 0, clamped: 0, since: None }
    }

    /// One block as it leaves (its first channel) and what the limiter did to it; a line once a second.
    fn add(&mut self, played: &[f32], st: Stats) {
        self.energy += played.iter().map(|s| (*s as f64 / 32768.0).powi(2)).sum::<f64>();
        self.samples += played.len() as u64;
        self.peak = self.peak.max(st.peak);
        self.least_gain = self.least_gain.min(st.least_gain);
        self.over_ceiling += st.over_ceiling;
        self.over_full += st.over_full;
        self.clamped += st.clamped;
        let due = self.since.map(|t| t.elapsed().as_millis() >= 1000).unwrap_or(true);
        if due {
            if self.samples > 0 && self.since.is_some() {
                let db = |x: f64| 20.0 * x.max(1e-9).log10();
                log::info!(
                    "playout level: {:.1} dBFS, peak {:.2} dBFS; the limiter took up to {:.1} dB off, {} samples were above its ceiling and {} above full scale before it{}",
                    db((self.energy / self.samples as f64).sqrt()),
                    db(self.peak as f64 / 32768.0),
                    db(1.0 / self.least_gain.max(1e-6) as f64),
                    self.over_ceiling,
                    self.over_full,
                    if self.clamped > 0 { format!(", {} cut by its safety net", self.clamped) } else { String::new() }
                );
            }
            *self = PlayoutLog { since: Some(Instant::now()), ..PlayoutLog::new() };
        }
    }
}

static PLAYOUT: Mutex<Option<Playout>> = Mutex::new(None);

/// Called by WebRTC on its playout thread for every 10 ms that is about to be played, all voices mixed
/// (its render pre-processing): the volume's boost and the limiter, in place. WebRTC writes what comes
/// out back into what plays and takes it as the echo canceller's reference.
///
/// It hands over the loudspeaker's channels (two on a computer: this WebRTC keeps the render channels),
/// at the rate its echo canceller works at: the microphone's, but no more than 32 kHz, and 16 kHz before
/// any microphone has been processed (`the_volume_and_the_limiter_work_inside_webrtc`). It brings the
/// sound back to the loudspeaker's rate after. Never waits for anything.
unsafe extern "C" fn on_playout(channels: *const *mut f32, count: usize, frames: usize, rate: i32) {
    if channels.is_null() || count == 0 || frames == 0 {
        return;
    }
    let Ok(mut guard) = PLAYOUT.try_lock() else { return };
    let p = guard.get_or_insert_with(|| Playout {
        limiter: Limiter::new(),
        rate: 0,
        channels: 0,
        log: std::env::var_os("VOICEROOM_PLAYOUT_LOG").map(|_| PlayoutLog::new()),
    });
    if (rate, count) != (p.rate, p.channels) {
        p.rate = rate;
        p.channels = count;
        p.limiter.reset();
        log::info!("the sound to be played comes through the app at {rate} Hz, {count} channel(s), {frames} samples at a time: the volume above 50 % and the limiter work on it");
    }
    let n = count.min(MAX_CHANNELS);
    let mut chans: [&mut [f32]; MAX_CHANNELS] = Default::default();
    for (c, slot) in chans.iter_mut().enumerate().take(n) {
        let ptr = *channels.add(c);
        if ptr.is_null() {
            return;
        }
        *slot = std::slice::from_raw_parts_mut(ptr, frames);
    }
    let st = p.limiter.process(&mut chans[..n], rate, f32::from_bits(BOOST.load(Ordering::Relaxed)));
    if let Some(log) = p.log.as_mut() {
        log.add(&chans[0][..], st);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests that go through the hook share it (and the Strong switch): one at a time.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    fn level(x: &[f32]) -> f64 {
        (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
    }

    /// How much of `x` is a sine of `hz` (0 to 1 of its energy), at the sample rate `rate`.
    fn share(x: &[f32], hz: f64, rate: f64) -> f64 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (n, v) in x.iter().enumerate() {
            let a = std::f64::consts::TAU * hz * n as f64 / rate;
            re += *v as f64 * a.cos();
            im += *v as f64 * a.sin();
        }
        let n = x.len() as f64;
        2.0 * (re * re + im * im) / (n * n) / level(x).powi(2).max(1e-30)
    }

    /// Speech-like sound (harmonics of a moving pitch) that comes and goes, over steady noise: after
    /// RNNoise the noise between the stretches of voice must be much quieter once the voice has died
    /// away, and the voice must still be there.
    #[test]
    fn rnnoise_takes_noise_out() {
        let mut seed = 12345u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((seed >> 8) as f32 / 8_388_608.0 - 1.0) * 1500.0
        };
        let rate = 48_000usize;
        let total = rate * 8;
        let voiced = |n: usize| (n / rate) % 2 == 1; // a second of noise alone, a second with the voice
        let input: Vec<f32> = (0..total)
            .map(|n| {
                let t = n as f32 / rate as f32;
                let voice = if voiced(n) {
                    let f0 = 140.0 + 20.0 * (t * 3.0).sin();
                    (1..=12).map(|h| (std::f32::consts::TAU * f0 * h as f32 * t).sin() / h as f32).sum::<f32>() * 5000.0
                } else {
                    0.0
                };
                voice + noise()
            })
            .collect();
        let mut st = DenoiseState::new();
        let mut out = input.clone();
        for piece in out.chunks_exact_mut(DenoiseState::FRAME_SIZE) {
            denoise(&mut st, piece);
        }
        // from the fourth second on; of each second only its second half (what the filter has settled to)
        let rms = |x: &[f32], want_voiced: bool| {
            let pick: Vec<f32> = x.iter().enumerate().skip(rate * 4).filter(|(n, _)| voiced(*n) == want_voiced && n % rate >= rate / 2).map(|(_, v)| *v).collect();
            (pick.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / pick.len() as f64).sqrt()
        };
        let (noise_in, noise_out) = (rms(&input, false), rms(&out, false));
        let (voice_in, voice_out) = (rms(&input, true), rms(&out, true));
        let drop_db = 20.0 * (noise_in / noise_out.max(1e-6)).log10();
        let voice_db = 20.0 * (voice_out / voice_in).log10();
        println!("noise alone: {drop_db:.1} dB quieter; the stretches with the voice: {voice_db:+.1} dB");
        assert!(drop_db > 12.0, "noise only {drop_db:.1} dB quieter");
        assert!(voice_db > -6.0, "the voice lost {voice_db:.1} dB");
    }

    /// The whole way as in a call: WebRTC's audio processing (the stand-alone one, built with the same
    /// hook as a call's) is given noise, and the hook's RNNoise must take it out; with Strong off the
    /// sound must come back as it went in. No sound device is involved. At 48 kHz, and at the slower
    /// rates WebRTC runs at for a microphone that gives no more (16 kHz: a headset in hands-free mode).
    ///
    /// The noise is a fan's: hiss with its highs turned down (the same corner, about 800 Hz, at every
    /// rate). Plain hiss is no test: RNNoise was not trained on it, and how much of it goes depends on
    /// its level and width from one second to the next.
    #[test]
    fn the_hook_runs_inside_webrtc() {
        use livekit::webrtc::native::apm::AudioProcessingModule;
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        start();
        for rate in [48_000, 16_000, 32_000, 8_000] {
            let keep = 0.9f32.powf(48_000.0 / rate as f32);
            let (mut seed, mut low) = (99u32, 0.0f32);
            let mut piece = || -> Vec<i16> {
                (0..rate / 100)
                    .map(|_| {
                        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        let hiss = ((seed >> 8) as f32 / 8_388_608.0 - 1.0) * 2000.0;
                        low = keep * low + (1.0 - keep).sqrt() * hiss;
                        low as i16
                    })
                    .collect()
            };
            let level = |x: &[i16]| (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
            // none of WebRTC's own filters: what changes the sound can only be the hook
            let mut apm = AudioProcessingModule::new(false, false, false, false);
            let mut run = |strong: bool| -> (f64, f64) {
                set_strong(strong);
                let (mut before, mut after) = (0.0, 0.0);
                for i in 0..200 {
                    let mut data = piece();
                    let was = level(&data);
                    apm.process_stream(&mut data, rate, 1).expect("processing failed");
                    if i >= 100 {
                        before += was;
                        after += level(&data);
                    }
                }
                (before / 100.0, after / 100.0)
            };
            let (b, a) = run(false);
            let off_db = 20.0 * (a / b).log10();
            let (b, a) = run(true);
            let strong_db = 20.0 * (a / b).log10();
            set_strong(false);
            println!("{rate} Hz, a fan's noise through WebRTC's processing: Strong off {off_db:+.1} dB, Strong on {strong_db:+.1} dB");
            assert!(off_db.abs() < 1.0, "{rate} Hz: with Strong off the sound changed by {off_db:.1} dB");
            assert!(strong_db < -20.0, "{rate} Hz: with Strong on the noise is only {strong_db:.1} dB quieter");
            assert!(own::<256>().is_some(), "{rate} Hz: the look at the own microphone's sound got nothing");
        }
    }

    /// A whistle into a microphone that WebRTC runs at 16 kHz (what 0.4.0 lost on Windows): the app's
    /// look at the own sound must hold that tone, at 48 kHz, at its level, and with Strong on the
    /// tone must still go out, at 16 kHz.
    #[test]
    fn a_slow_microphone_still_reaches_the_ring() {
        use livekit::webrtc::native::apm::AudioProcessingModule;
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        start();
        for (rate, hz) in [(16_000, 2000.0), (32_000, 3000.0), (8_000, 1000.0)] {
            let mut apm = AudioProcessingModule::new(false, false, false, false);
            let tone = |n: usize| (0.2 * 32767.0 * (std::f64::consts::TAU * hz * n as f64 / rate as f64).sin()) as i16;
            let per = (rate / 100) as usize;
            for strong in [false, true] {
                set_strong(strong);
                let mut sent = Vec::new();
                for i in 0..100 {
                    let mut data: Vec<i16> = (0..per).map(|k| tone(i * per + k)).collect();
                    apm.process_stream(&mut data, rate, 1).expect("processing failed");
                    if i >= 50 {
                        sent.extend(data.iter().map(|v| *v as f32 / 32768.0));
                    }
                }
                let look: [f32; KEEP] = own().expect("no look at the own sound");
                let (lvl, part) = (20.0 * (level(&look) / (0.2 / 2f64.sqrt())).log10(), share(&look, hz, 48_000.0));
                let (out_lvl, out_part) = (20.0 * (level(&sent) / (0.2 / 2f64.sqrt())).log10(), share(&sent, hz, rate as f64));
                println!("{rate} Hz microphone, {hz} Hz tone, Strong {}: the look at 48 kHz {lvl:+.1} dB, {:.1} % that tone; sent {out_lvl:+.1} dB, {:.1} % that tone", if strong { "on" } else { "off" }, part * 100.0, out_part * 100.0);
                if !strong {
                    assert!(lvl.abs() < 0.5 && part > 0.99, "{rate} Hz: the look holds the tone at {lvl:+.1} dB, {:.1} %", part * 100.0);
                    assert!(out_lvl.abs() < 0.1 && out_part > 0.999, "{rate} Hz: with Strong off the sound that is sent changed");
                } else {
                    // RNNoise may take a steady tone for noise and turn it down, but what stays is that tone
                    assert!(out_part > 0.9 || out_lvl < -30.0, "{rate} Hz: with Strong on the sound that is sent is {:.1} % that tone", out_part * 100.0);
                }
            }
            set_strong(false);
        }
    }

    /// The volume and the limiter inside WebRTC's own processing, as in a call:
    /// - the echo canceller is on, and the microphone comes first (it sets the rate the echo canceller
    ///   works at);
    /// - then the mix to be played arrives, 10 ms of 16-bit stereo at 48 kHz at a time.
    ///
    /// What WebRTC gives back is what would be played. At 50 % it is the sound as it came. At 100 % a
    /// quiet tone is twice as loud, and a loud one (it would peak at +4 dBFS) sits at the ceiling and is
    /// still one tone.
    ///
    /// WebRTC hands the hook the sound at the rate its echo canceller works at, and brings it back to
    /// 48 kHz after. That is the microphone's rate, but no more than 32 kHz in this WebRTC (its
    /// `maximum_internal_processing_rate`), and 16 kHz before any microphone has been processed. So what
    /// is played has gone through that rate since 0.5.1 put the render pre-processing in. The line
    /// printed says which rate it was and what it does to a 10 kHz tone. On the way back to 48 kHz a
    /// peak can land a little above the ceiling, between the hook's samples: the ceiling's 1 dB below
    /// full scale is for that.
    #[test]
    fn the_volume_and_the_limiter_work_inside_webrtc() {
        use crate::limiter::CEILING;
        use livekit::webrtc::native::apm::AudioProcessingModule;
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        start();
        for mic_rate in [Some(48_000i32), Some(16_000), None] {
            *PLAYOUT.lock().unwrap_or_else(|e| e.into_inner()) = None; // a new call: no gain held from the one before
            let mut apm = AudioProcessingModule::new(true, false, false, false);
            if let Some(rate) = mic_rate {
                let mut mic = vec![0i16; (rate / 100) as usize];
                apm.process_stream(&mut mic, rate, 1).expect("the microphone's piece failed");
            }
            // one second of a tone through the playout at `volume`: what went in and what came out,
            // without the first 200 ms (the volume glides, the gain comes back from the tone before)
            let mut play = |volume: u32, hz: f64, amp: f64| -> (Vec<f32>, Vec<f32>) {
                set_volume(volume);
                let (mut sent, mut back) = (Vec::new(), Vec::new());
                for i in 0..100usize {
                    let mut data: Vec<i16> = (0..480usize)
                        .flat_map(|k| {
                            let t = (i * 480 + k) as f64 / 48_000.0;
                            let v = (amp * (std::f64::consts::TAU * hz * t).sin()).round() as i16;
                            [v, v]
                        })
                        .collect();
                    let was: Vec<f32> = data.iter().step_by(2).map(|v| *v as f32).collect();
                    apm.process_reverse_stream(&mut data, 48_000, 2).expect("the playout's piece failed");
                    if i >= 20 {
                        sent.extend(was);
                        back.extend(data.iter().step_by(2).map(|v| *v as f32));
                    }
                }
                (sent, back)
            };
            let peak = |x: &[f32]| x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            let db = |a: f64, b: f64| 20.0 * (a / b).log10();
            let (quiet, at_50) = play(50, 1000.0, 3000.0);
            let (high, high_back) = play(50, 10_000.0, 3000.0);
            let (_, at_100) = play(100, 1000.0, 3000.0);
            let (_, loud) = play(100, 440.0, 26_000.0);
            let (gain_50, gain_100) = (db(level(&at_50), level(&quiet)), db(level(&at_100), level(&quiet)));
            let (loud_peak, loud_part) = (peak(&loud), share(&loud, 440.0, 48_000.0));
            let (rate, channels) = PLAYOUT.lock().ok().and_then(|p| p.as_ref().map(|p| (p.rate, p.channels))).unwrap_or((0, 0));
            let mic = mic_rate.map(|r| format!("{r} Hz microphone")).unwrap_or("no microphone yet".to_string());
            println!(
                "{mic}: the hook gets {rate} Hz, {channels} channel(s); a quiet tone at 50 % {gain_50:+.2} dB, at 100 % {gain_100:+.2} dB ({:.3} % that tone); a tone at -2 dBFS at 100 %: peak {:.2} dBFS, {:.4} % that tone; a 10 kHz tone at 50 %: {:+.1} dB",
                share(&at_100, 1000.0, 48_000.0) * 100.0,
                db(loud_peak as f64, 32768.0),
                loud_part * 100.0,
                db(level(&high_back).max(1e-3), level(&high))
            );
            assert!(rate > 0 && channels > 0, "{mic}: the playout hook was not called");
            assert!(gain_50.abs() < 0.1 && (gain_100 - 6.02).abs() < 0.1, "{mic}: {gain_50:+.2} dB at 50 %, {gain_100:+.2} dB at 100 %");
            assert!(share(&at_100, 1000.0, 48_000.0) > 0.999, "{mic}: the quiet tone at 100 % is not one tone");
            // the ceiling at the hook's rate; back at 48 kHz a little more between its samples, never full scale
            assert!(loud_peak <= 1.02 * CEILING && loud_peak > 0.97 * CEILING, "{mic}: the loud tone peaks at {loud_peak}");
            assert!(loud_part > 0.999, "{mic}: the loud tone is {:.3} % that tone", loud_part * 100.0);
        }
        set_volume(50);
    }

    /// The rate changer by itself: a tone keeps its level and stays one tone on the way up, a tone
    /// above the slower rate's half is kept out on the way down, and up and down again gives the
    /// sound back, 2 x 24 samples later.
    #[test]
    fn the_rate_changer_keeps_a_tone_and_folds_nothing_over() {
        for (l, m, rate) in [(3usize, 1usize, 16_000.0f64), (6, 1, 8_000.0), (3, 2, 32_000.0)] {
            let per = (rate / 100.0) as usize;
            let (mut up, mut down) = (Resampler::new(l, m), Resampler::new(m, l));
            let hz = rate * 0.2;
            let (mut wide_all, mut back_all, mut in_all) = (Vec::new(), Vec::new(), Vec::new());
            for i in 0..60 {
                let piece: Vec<f32> = (0..per).map(|k| (std::f64::consts::TAU * hz * (i * per + k) as f64 / rate).sin() as f32).collect();
                let mut wide = [0.0f32; PIECE];
                up.run(&piece, &mut wide);
                let mut back = vec![0.0f32; per];
                down.run(&wide, &mut back);
                if i >= 10 {
                    wide_all.extend_from_slice(&wide);
                    back_all.extend_from_slice(&back);
                    in_all.extend_from_slice(&piece);
                }
            }
            let up_db = 20.0 * (level(&wide_all) / level(&in_all)).log10();
            let part = share(&wide_all, hz, 48_000.0);
            assert!(up_db.abs() < 0.05 && part > 0.9999, "{rate} Hz up: {up_db:+.2} dB, {:.3} % the tone", part * 100.0);
            // up and down again: the same samples, 2 * REACH later
            let late = 2 * REACH;
            let err = level(&in_all[..in_all.len() - late].iter().zip(&back_all[late..]).map(|(a, b)| a - b).collect::<Vec<f32>>());
            assert!(err < 0.002, "{rate} Hz up and down again is off by {err:.4}");
            // a tone between the slower rate's half and 48 kHz's half must not come down as another tone
            let high = rate * 0.6;
            let mut down = Resampler::new(m, l);
            let mut out_all = Vec::new();
            for i in 0..60 {
                let wide: Vec<f32> = (0..PIECE).map(|k| (std::f64::consts::TAU * high * (i * PIECE + k) as f64 / 48_000.0).sin() as f32).collect();
                let mut out = vec![0.0f32; per];
                down.run(&wide, &mut out);
                if i >= 10 {
                    out_all.extend_from_slice(&out);
                }
            }
            let fold_db = 20.0 * (level(&out_all) / (1.0 / 2f64.sqrt())).max(1e-9).log10();
            println!("{rate} Hz: up {up_db:+.3} dB, up and down again off by {err:.5}, a tone at {high} Hz comes down at {fold_db:.0} dB");
            assert!(fold_db < -70.0, "{rate} Hz: a tone at {high} Hz comes down at {fold_db:.0} dB");
        }
    }

    #[test]
    fn newest_samples_in_order() {
        let mut t = Tail::new();
        for i in 0..(KEEP + 10) {
            t.push(i as f32);
        }
        let last: [f32; 4] = t.newest();
        assert_eq!(last, [(KEEP + 6) as f32, (KEEP + 7) as f32, (KEEP + 8) as f32, (KEEP + 9) as f32]);
    }

    /// A look moves through the newest piece as it is played: at the piece's start when it has just
    /// arrived, 48 samples further every millisecond, at its end after its 10 ms.
    #[test]
    fn a_look_follows_the_playing_of_the_newest_piece() {
        let mut t = Tail::new();
        t.push_piece((0..480).map(|i| i as f32));
        t.push_piece((480..960).map(|i| i as f32));
        let at = |ms: f64| -> f32 { t.newest_at::<4>(t.last + std::time::Duration::from_secs_f64(ms / 1000.0)).0[3] };
        assert_eq!(at(0.0), 479.0); // the piece before is played, of the new one nothing yet
        assert!((at(2.0) - (479.0 + 96.0)).abs() <= 1.0);
        assert!((at(5.0) - (479.0 + 240.0)).abs() <= 1.0);
        assert!((at(9.5) - (479.0 + 456.0)).abs() <= 1.0);
        assert_eq!(at(10.7), 959.0); // all of it
        assert_eq!(at(40.0), 959.0);
        // and it says which sample that is: the same number means the same sound
        let nr = |ms: f64| t.newest_at::<4>(t.last + std::time::Duration::from_secs_f64(ms / 1000.0)).1;
        assert_eq!((nr(0.0), nr(10.7), nr(40.0)), (480, 960, 960));
    }

    /// Pieces that come 10 ms apart, a little early or late as they do: the playing keeps to the newest
    /// piece (a piece that comes 1 ms early waits that 1 ms, no more piles up).
    #[test]
    fn evenly_arriving_sound_is_played_as_it_comes() {
        let mut t = Tail::new();
        let t0 = Instant::now();
        let ms = |x: f64| t0 + std::time::Duration::from_secs_f64(x / 1000.0);
        let mut n = 0;
        for (k, jitter) in [0.0, 0.6, -0.8, 0.3, -1.0, 0.9, 0.0, -0.5, 0.4, 0.0].iter().enumerate() {
            t.push_piece_at((n..n + 480).map(|i| i as f32), ms(10.0 * k as f64 + jitter));
            n += 480;
            // 5 ms after its time the playing is in the middle of this piece, within the jitter
            let (x, _) = t.newest_at::<4>(ms(10.0 * k as f64 + 5.0));
            let want = (n - 480 + 240) as f32;
            assert!((x[3] - want).abs() <= 60.0, "piece {k}: the look ends at sample {}, in step it would at {want}", x[3]);
        }
    }

    /// Sound that comes eight pieces at a time, every 80 ms (a computer that does not hand it over every
    /// 10 ms): once that is seen, the playing runs through each bunch at the sound's own speed, so looks
    /// 10 ms apart see sound 10 ms apart. (0.5.0 saw the last 10 ms of each bunch and then stood still.)
    #[test]
    fn sound_that_comes_in_bunches_is_played_through() {
        let mut t = Tail::new();
        let t0 = Instant::now();
        let ms = |x: f64| t0 + std::time::Duration::from_secs_f64(x / 1000.0);
        let mut n = 0;
        let mut bunch = |t: &mut Tail, at: f64| {
            for k in 0..8 {
                t.push_piece_at((n..n + 480).map(|i| i as f32), ms(at + 0.01 * k as f64));
                n += 480;
            }
        };
        bunch(&mut t, 0.0);
        bunch(&mut t, 80.0);
        bunch(&mut t, 160.0);
        // the third bunch: its 80 ms of sound are played over the next 80 ms
        let first = (2 * 8 * 480) as f32;
        for step in 1..8 {
            let (x, nr) = t.newest_at::<4>(ms(160.0 + 10.0 * step as f64));
            let want = first + 480.0 * step as f32;
            assert!((x[3] - want).abs() <= 8.0, "{} ms into the bunch the look ends at sample {}, not near {want}", 10 * step, x[3]);
            assert_eq!(nr as f32, x[3] + 1.0);
        }
        // after a hole (nothing for half a second) the playing does not hang back: the newest piece from its start
        t.push_piece_at((n..n + 480).map(|i| i as f32), ms(160.0 + 600.0));
        assert_eq!(t.newest_at::<4>(ms(160.0 + 600.0)).0[3], (n - 1) as f32);
    }
}
