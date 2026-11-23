//! The app's hands on the sound that WebRTC handles by itself, through four small functions added to
//! LiveKit's glue code (vendor/webrtc-sys, VENDOR.md):
//!
//!  - the "Strong" noise filter: RNNoise on what the microphone sends, as in the web app (there the
//!    same network runs as WebAssembly). It works on WebRTC's own 10 ms pieces, after echo cancellation
//!    and gain control; WebRTC's own noise filter is off while Strong is on, so the two don't work on
//!    the same sound.
//!  - the volume: how loud the others are on this device, 0 to 2 (the slider's 50 % is 1).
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
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Instant,
};

use nnnoiseless::DenoiseState;

type Hook = unsafe extern "C" fn(*mut f32, usize, i32);

extern "C" {
    fn voiceroom_set_capture_hook(hook: Option<Hook>);
    fn voiceroom_set_render_hook(hook: Option<Hook>);
    fn voiceroom_set_playout_volume(gain: f64);
    fn voiceroom_set_send_bitrate(bits_per_second: i32) -> i32;
}

/// How many of the newest samples are kept for the rings and the whistle look (about 43 ms: the
/// whistle look's 1024 samples, and the piece that a browser would still be playing).
pub const KEEP: usize = 2048;



/// The rate RNNoise and the rings work at, and one 10 ms piece of it.
const RATE: i32 = 48_000;
const PIECE: usize = DenoiseState::FRAME_SIZE;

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
pub struct Tail {
    samples: [f32; KEEP],
    at: usize,
    pub last: Instant,
    /// How many samples the newest piece had.
    piece: usize,
}

impl Tail {
    pub fn new() -> Self {
        Tail { samples: [0.0; KEEP], at: 0, last: Instant::now(), piece: 0 }
    }

    pub fn push(&mut self, s: f32) {
        self.samples[self.at] = s;
        self.at = (self.at + 1) % KEEP;
    }

    /// One piece of sound as it arrives (10 ms at 48 kHz).
    pub fn push_piece(&mut self, piece: impl ExactSizeIterator<Item = f32>) {
        self.piece = piece.len().min(KEEP / 2);
        for s in piece {
            self.push(s);
        }
        self.last = Instant::now();
    }

    /// The `N` samples up to `back` samples before the newest one, oldest first.
    fn upto<const N: usize>(&self, back: usize) -> [f32; N] {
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

    /// The `N` samples up to where the newest piece has been played at `now` (it starts playing when
    /// it arrives): what a browser's analyser holds at that moment.
    pub fn newest_at<const N: usize>(&self, now: Instant) -> [f32; N] {
        let played = (now.saturating_duration_since(self.last).as_secs_f64() * RATE as f64) as usize;
        self.upto(self.piece.saturating_sub(played))
    }

    pub fn fresh(&self) -> bool {
        self.last.elapsed().as_millis() < 250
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

fn feed_own_f32(piece: &[f32]) {
    if let Ok(mut own) = OWN.try_lock() {
        own.get_or_insert_with(Tail::new).push_piece(piece.iter().map(|s| *s / 32768.0));
    }
}

/// The test tone stands in for a microphone (bench): its samples are your own sound.
pub fn feed_own(piece: &[i16]) {
    if let Ok(mut own) = OWN.lock() {
        own.get_or_insert_with(Tail::new).push_piece(piece.iter().map(|s| *s as f32 / 32768.0));
    }
}

/// Your own microphone's newest sound as it is sent, if any arrived in the last moment.
#[cfg(test)]
pub fn own<const N: usize>() -> Option<[f32; N]> {
    let own = OWN.lock().ok()?;
    own.as_ref().filter(|t| t.fresh()).map(|t| t.newest::<N>())
}

/// Your own microphone's sound as it is sent, as a browser's analyser would hold it at `now` (see
/// `Tail::newest_at`), with the moment the newest of it arrived (the whistle look needs to know whether
/// it is new). None if none arrived in the last moment.
pub fn own_at<const N: usize>(now: Instant) -> Option<([f32; N], Instant)> {
    let own = OWN.lock().ok()?;
    own.as_ref().filter(|t| t.fresh()).map(|t| (t.newest_at::<N>(now), t.last))
}

/// Hooks the app into the microphone's sound. Once, at the start.
pub fn start() {
    unsafe { voiceroom_set_capture_hook(Some(on_capture)) };
    if std::env::var_os("VOICEROOM_PLAYOUT_LOG").is_some() {
        unsafe { voiceroom_set_render_hook(Some(on_render)) }; // a test aid: how loud is what would be played
    }
}

/// "Strong" on or off. (WebRTC's own filter is switched by the room, together with this.)
pub fn set_strong(on: bool) {
    if STRONG.swap(on, Ordering::Relaxed) != on {
        log::info!("Strong noise suppression (RNNoise): {}", if on { "on" } else { "off" });
    }
}

/// The volume slider: 0 to 100, where 50 is the sound as it arrives and 100 twice that.
pub fn set_volume(percent: u32) {
    unsafe { voiceroom_set_playout_volume(percent.min(100) as f64 / 50.0) };
}

/// The most the microphone may be sent at from now on, in bits per second: what the page does with
/// its sender's setParameters. False while no microphone is being sent (or the engine refused).
pub fn set_send_bitrate(bits_per_second: u64) -> bool {
    unsafe { voiceroom_set_send_bitrate(bits_per_second.min(510_000) as i32) > 0 }
}

// ---- test aid: the level of what would be played, logged once a second (VOICEROOM_PLAYOUT_LOG=1)

static PLAYOUT: Mutex<(f64, u64, Option<Instant>)> = Mutex::new((0.0, 0, None));

unsafe extern "C" fn on_render(samples: *mut f32, frames: usize, _rate: i32) {
    if samples.is_null() {
        return;
    }
    let piece = std::slice::from_raw_parts(samples, frames);
    let Ok(mut p) = PLAYOUT.try_lock() else { return };
    p.0 += piece.iter().map(|s| (*s as f64 / 32768.0).powi(2)).sum::<f64>();
    p.1 += frames as u64;
    let due = p.2.map(|t| t.elapsed().as_millis() >= 1000).unwrap_or(true);
    if due {
        if p.1 > 0 && p.2.is_some() {
            let rms = (p.0 / p.1 as f64).sqrt();
            log::info!("playout level: {:.1} dBFS", 20.0 * rms.max(1e-9).log10());
        }
        *p = (0.0, 0, Some(Instant::now()));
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
        let at = |ms: f64| -> f32 { t.newest_at::<4>(t.last + std::time::Duration::from_secs_f64(ms / 1000.0))[3] };
        assert_eq!(at(0.0), 479.0); // the piece before is played, of the new one nothing yet
        assert!((at(2.0) - (479.0 + 96.0)).abs() <= 1.0);
        assert!((at(5.0) - (479.0 + 240.0)).abs() <= 1.0);
        assert!((at(9.5) - (479.0 + 456.0)).abs() <= 1.0);
        assert_eq!(at(10.7), 959.0); // all of it
        assert_eq!(at(40.0), 959.0);
    }
}
