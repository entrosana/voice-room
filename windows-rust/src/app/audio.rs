//! The app's hands on the sound that WebRTC handles by itself, through three small functions added to
//! LiveKit's glue code (vendor/webrtc-sys, VENDOR.md):
//!
//!  - the "Strong" noise filter: RNNoise on what the microphone sends, as in the web app (there the
//!    same network runs as WebAssembly). It works on WebRTC's own 10 ms pieces, after echo cancellation
//!    and gain control; WebRTC's own noise filter is off while Strong is on, so the two don't work on
//!    the same sound.
//!  - the volume: how loud the others are on this device, 0 to 2 (the slider's 50 % is 1).
//!  - a look at your own microphone's sound as it is sent, for the ring around your own avatar.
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
}

/// How many of the newest samples are kept for the rings and the whistle look (about 21 ms).
pub const KEEP: usize = 1024;

/// The newest samples of one sound, in time order when read.
pub struct Tail {
    samples: [f32; KEEP],
    at: usize,
    pub last: Instant,
}

impl Tail {
    pub fn new() -> Self {
        Tail { samples: [0.0; KEEP], at: 0, last: Instant::now() }
    }

    pub fn push(&mut self, s: f32) {
        self.samples[self.at] = s;
        self.at = (self.at + 1) % KEEP;
    }

    /// The newest `N` samples, oldest first.
    pub fn newest<const N: usize>(&self) -> [f32; N] {
        let mut out = [0.0; N];
        for (i, o) in out.iter_mut().enumerate() {
            *o = self.samples[(self.at + KEEP - N + i) % KEEP];
        }
        out
    }

    pub fn fresh(&self) -> bool {
        self.last.elapsed().as_millis() < 250
    }
}

struct Capture {
    denoise: Box<DenoiseState<'static>>,
    /// Strong was on for the piece before: the filter's memory is current.
    warm: bool,
    told_rate: bool,
}

static STRONG: AtomicBool = AtomicBool::new(false);
static CAPTURE: Mutex<Option<Capture>> = Mutex::new(None);
static OWN: Mutex<Option<Tail>> = Mutex::new(None);

/// One 10 ms piece of the microphone through RNNoise, in place. `piece` is in the range of 16-bit
/// numbers, 480 samples at 48 kHz: what RNNoise is made for.
fn denoise(state: &mut DenoiseState<'static>, piece: &mut [f32]) {
    let mut out = [0.0f32; DenoiseState::FRAME_SIZE];
    state.process_frame(&mut out, piece);
    piece.copy_from_slice(&out);
}

/// Called by WebRTC on its capture thread for every 10 ms of microphone. Never waits for anything.
unsafe extern "C" fn on_capture(samples: *mut f32, frames: usize, rate: i32) {
    if samples.is_null() || frames == 0 {
        return;
    }
    let piece = std::slice::from_raw_parts_mut(samples, frames);
    if let Ok(mut guard) = CAPTURE.try_lock() {
        let c = guard.get_or_insert_with(|| Capture { denoise: DenoiseState::new(), warm: false, told_rate: false });
        if STRONG.load(Ordering::Relaxed) {
            if rate == 48_000 && frames == DenoiseState::FRAME_SIZE {
                if !c.warm {
                    c.denoise = DenoiseState::new(); // a fresh start: nothing of an earlier sound in it
                    c.warm = true;
                }
                denoise(&mut c.denoise, piece);
            } else if !c.told_rate {
                c.told_rate = true;
                log::warn!("Strong noise suppression needs 48 kHz from the sound engine, it gives {rate} Hz: not filtered");
            }
        } else {
            c.warm = false;
        }
    }
    if rate == 48_000 {
        feed_own_f32(piece);
    }
}

fn feed_own_f32(piece: &[f32]) {
    if let Ok(mut own) = OWN.try_lock() {
        let tail = own.get_or_insert_with(Tail::new);
        for s in piece {
            tail.push(*s / 32768.0);
        }
        tail.last = Instant::now();
    }
}

/// The test tone stands in for a microphone (bench): its samples are your own sound.
pub fn feed_own(piece: &[i16]) {
    if let Ok(mut own) = OWN.lock() {
        let tail = own.get_or_insert_with(Tail::new);
        for s in piece {
            tail.push(*s as f32 / 32768.0);
        }
        tail.last = Instant::now();
    }
}

/// Your own microphone's newest sound as it is sent, if any arrived in the last moment.
pub fn own<const N: usize>() -> Option<[f32; N]> {
    let own = OWN.lock().ok()?;
    own.as_ref().filter(|t| t.fresh()).map(|t| t.newest::<N>())
}

/// The same with the moment that sound arrived (the whistle look needs to know whether it is new).
pub fn own_with_time<const N: usize>() -> Option<([f32; N], Instant)> {
    let own = OWN.lock().ok()?;
    own.as_ref().filter(|t| t.fresh()).map(|t| (t.newest::<N>(), t.last))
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
    /// sound must come back as it went in. No sound device is involved.
    #[test]
    fn the_hook_runs_inside_webrtc() {
        use livekit::webrtc::native::apm::AudioProcessingModule;
        let mut seed = 99u32;
        let mut piece = || -> Vec<i16> {
            (0..480)
                .map(|_| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (((seed >> 8) as f32 / 8_388_608.0 - 1.0) * 2000.0) as i16
                })
                .collect()
        };
        let level = |x: &[i16]| (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
        // none of WebRTC's own filters: what changes the sound can only be the hook
        let mut apm = AudioProcessingModule::new(false, false, false, false);
        start();
        let mut run = |strong: bool| -> (f64, f64) {
            set_strong(strong);
            let (mut before, mut after) = (0.0, 0.0);
            for i in 0..200 {
                let mut data = piece();
                let was = level(&data);
                apm.process_stream(&mut data, 48_000, 1).expect("processing failed");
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
        println!("noise through WebRTC's processing: Strong off {off_db:+.1} dB, Strong on {strong_db:+.1} dB");
        assert!(off_db.abs() < 1.0, "with Strong off the sound changed by {off_db:.1} dB");
        assert!(strong_db < -12.0, "with Strong on the noise is only {strong_db:.1} dB quieter");
        assert!(own::<256>().is_some(), "the look at the own microphone's sound got nothing");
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
}
