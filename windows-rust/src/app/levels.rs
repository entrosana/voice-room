//! The rings' levels and the whistle test, on a clock of their own while in a room, whatever the
//! window is doing.
//!
//! Why its own clock: every look smooths what the look before left (the analyser's 0.7, the bars'
//! decay of 0.84), so how fast a ring rises and falls depends on how often it is looked at. Until 0.4.0
//! the window looked while it drew, and drew when a timer and the screen let it: every 45 to 110 ms on
//! the bench, where the page's ring had moved 33 ms ago (site/app.js: FRAME_MS = 33 between two looks).
//! Now the looks have a pace of their own, and the window only draws the newest one: it is asked for a
//! frame after each look that changed something.
//!
//! The pace: 60 looks a second, twice the page's 30 (owner, 2026-11-23, when the app's ring had the
//! page's pace and matched it bar for bar: «can you make it sample even faster ?», then "60 looks a
//! second"). The smoothing and the decay are the page's per second, spread over twice the looks, so a
//! ring rises and falls as fast as the page's; it only moves in finer steps and answers a new sound
//! within 17 ms instead of 33. `LOOKS` back at 30 gives the page's ring to the number.
//!
//! One look, per person: the newest 256 samples of their sound (after decryption and decoding; your
//! own as it is sent) through what the page's AnalyserNode does, then the page's 20 bars; and a finer
//! look at the newest 1024 samples for a whistle (site/birds.js). Nothing is recorded or sent.
use std::{
    collections::HashMap,
    f32::consts::PI,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

use eframe::egui;

use crate::{
    audio,
    session::{self, Sound},
    widgets::{LogoLive, HALF},
};

/// Samples the ring's spectrum is made of (the page's analyser: fftSize 256).
pub const FFT: usize = 256;
/// Samples of the finer look for a whistle (the page's second analyser: fftSize 1024, 47 Hz per step).
pub const LOOK: usize = 1024;
/// Looks a second. The page has 30 (it draws when 33 ms have passed, on a screen that offers a frame
/// every 16.7 ms: every second one); the app twice that, a look for every frame of such a screen.
pub const LOOKS: u32 = 60;
/// The page's looks a second: what its smoothing and decay numbers are per.
const PAGE_LOOKS: u32 = 30;
/// Between two looks.
pub const TICK: Duration = Duration::from_nanos(1_000_000_000 / LOOKS as u64);
/// The whistle test keeps the page's pace, 30 looks a second: its rule counts looks in a row.
const WHISTLE_EVERY: u64 = (LOOKS / PAGE_LOOKS) as u64;

/// One of the page's per-look factors (its analyser's smoothing of 0.7, its bars' decay of 0.84),
/// for one of the app's looks: the same per second.
fn per_look(page: f32) -> f32 {
    page.powf(PAGE_LOOKS as f32 / LOOKS as f32)
}

// The whistle test's numbers (site/birds.js). A whistle is nearly one pure tone: the loudest frequency
// lies between 650 and 4500 Hz, and at least 92 % of the sound's energy sits within 190 Hz of it. Three
// such looks in a row (0.07 s) are a whistle.
// The quicker rule of 2026-11-23 (owner: «it works but it could be more reactive still»), as it was made
// for the page and the Android app the same day: until then six looks at 90 % and -55 dB. Measured there
// on 40 recordings of whistling: birds 67 ms after the first good look (before: 167 ms), 54 % of the
// whistled time shown (43 %), and in 76 minutes of reading aloud never more than 1 of the 3 looks.
/// Where a whistle's tone can be (Hz).
pub const F_LO: f32 = 650.0;
pub const F_HI: f32 = 4500.0;
const B_LO: f32 = 150.0; // the sound it is weighed against
const B_HI: f32 = 8000.0;
const LOBE: f32 = 190.0; // this far around the tone still counts as the tone (Hz)
const PURE: f32 = 0.92; // the tone's share of the energy
const LOUD: f32 = -62.0; // and its level (dB): a faint tone far away is no whistle
const ON: u32 = 3; // looks in a row to start
const OFF: u32 = 5; // and to stop
const AWAKE: f32 = 0.15; // ring bars below this: silence, not worth a look
const BIN_HZ: f32 = 48_000.0 / LOOK as f32;

/// One person's ring: the page's meter (an analyser's smoothed bins, and the 20 bar levels made of them).
#[derive(Clone)]
struct Meter {
    smooth: [f32; 41],
    lvl: [f32; HALF],
}

impl Default for Meter {
    fn default() -> Self {
        Meter { smooth: [0.0; 41], lvl: [0.0; HALF] }
    }
}

impl Meter {
    /// Someone's ring, from their sound: what the page's AnalyserNode does (fftSize 256, Blackman
    /// window, smoothing 0.7, -100 to -30 dB as 0 to 255), then the page's bars: the speech band,
    /// log-spaced, fast attack, slow decay.
    fn hear(&mut self, x: &[f32; FFT]) {
        let (window, turn) = tables();
        let (keep, decay) = (per_look(0.7), per_look(0.84));
        for (k, turn) in turn.iter().enumerate().skip(1) {
            let (mut re, mut im) = (0.0f32, 0.0f32);
            for n in 0..FFT {
                let v = x[n] * window[n];
                re += v * turn[n].0;
                im -= v * turn[n].1;
            }
            let mag = (re * re + im * im).sqrt() / FFT as f32;
            self.smooth[k] = keep * self.smooth[k] + (1.0 - keep) * mag;
        }
        for k in 0..HALF {
            let bin = 1 + ((k as f32 / (HALF as f32 - 1.0)).powf(1.7) * 39.0).round() as usize;
            let db = 20.0 * self.smooth[bin].max(1e-10).log10();
            let byte = (255.0 / 70.0 * (db + 100.0)).floor().clamp(0.0, 255.0);
            let v = ((byte / 255.0 - 0.2) / 0.8).max(0.0);
            self.lvl[k] = v.max(self.lvl[k] * decay);
        }
    }

    /// Your own ring where the sound engine hands the app no samples of your microphone, only how
    /// loud it is: the bars follow that loudness (in dB, on the page's scale), in a voice's usual
    /// shape, lows stronger than highs, kept alive by a slow wobble.
    fn own(&mut self, level: f32, t: f32) {
        let g = ((20.0 * level.max(1e-6).log10() + 50.0) / 40.0).clamp(0.0, 1.0);
        for k in 0..HALF {
            let tilt = 1.0 - 0.55 * (k as f32 / (HALF as f32 - 1.0));
            let wobble = 0.72 + 0.28 * (0.5 + 0.5 * (t * (5.0 + 0.37 * k as f32) + 1.9 * k as f32).sin());
            self.lvl[k] = (g * tilt * wobble).max(self.lvl[k] * per_look(0.84));
        }
    }

    fn fade(&mut self) {
        for l in &mut self.lvl {
            *l *= per_look(0.84);
        }
    }

    fn avg(&self) -> f32 {
        self.lvl.iter().sum::<f32>() / HALF as f32
    }
}

/// The Blackman window, and for the bins 0 to 40 of 256 samples the turning factors (cos, sin).
fn tables() -> &'static (Vec<f32>, Vec<Vec<(f32, f32)>>) {
    static T: OnceLock<(Vec<f32>, Vec<Vec<(f32, f32)>>)> = OnceLock::new();
    T.get_or_init(|| {
        use std::f32::consts::TAU;
        let n = FFT as f32;
        let window = (0..FFT).map(|i| 0.42 - 0.5 * (TAU * i as f32 / n).cos() + 0.08 * (2.0 * TAU * i as f32 / n).cos()).collect();
        let turn = (0..=40).map(|k| (0..FFT).map(|i| ((TAU * (k * i) as f32 / n).cos(), (TAU * (k * i) as f32 / n).sin())).collect()).collect();
        (window, turn)
    })
}

/// A spectrum as the web's AnalyserNode gives it without smoothing: dB per step of 47 Hz.
fn spectrum(x: &[f32; LOOK]) -> Vec<f32> {
    let n = LOOK;
    let (mut re, mut im): (Vec<f32>, Vec<f32>) = ((0..n).map(|i| x[i] * (0.42 - 0.5 * (2.0 * PI * i as f32 / n as f32).cos() + 0.08 * (4.0 * PI * i as f32 / n as f32).cos())).collect(), vec![0.0; n]);
    // the usual in-place transform: reorder, then combine in ever larger groups
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * PI / len as f32;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (c, s) = ((ang * k as f32).cos(), (ang * k as f32).sin());
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
    (0..n / 2).map(|k| 20.0 * ((re[k] * re[k] + im[k] * im[k]).sqrt() / n as f32).max(1e-12).log10()).collect()
}

/// One look: the tone's frequency in Hz when the sound is one pure tone in a whistle's range, else 0.
fn tone(db: &[f32]) -> f32 {
    let k0 = ((B_LO / BIN_HZ).ceil() as usize).max(1);
    let k1 = ((B_HI / BIN_HZ).floor() as usize).min(db.len() - 1);
    let power: Vec<f32> = db.iter().map(|d| 10f32.powf(d / 10.0)).collect();
    let (mut peak, mut total) = (k0, 0.0);
    for k in k0..=k1 {
        total += power[k];
        if db[k] > db[peak] {
            peak = k;
        }
    }
    let hz = peak as f32 * BIN_HZ;
    if total <= 0.0 || !(F_LO..=F_HI).contains(&hz) {
        return 0.0; // the loudest thing must be the whistle itself
    }
    let w = ((LOBE / BIN_HZ).round() as usize).max(2);
    let near: f32 = (peak.saturating_sub(w).max(k0)..=(peak + w).min(k1)).map(|k| power[k]).sum();
    if near >= PURE * total && 10.0 * near.log10() >= LOUD {
        hz
    } else {
        0.0
    }
}

/// One person's state over the looks for a whistle.
#[derive(Default)]
struct Ear {
    run: u32,
    miss: u32,
    on: bool,
    hz: f32,
    /// How many whistles began, and at which look the newest did.
    starts: u32,
    began: u64,
    /// When the sound it last looked at arrived: the same instant again is nothing new.
    heard: Option<Instant>,
}

impl Ear {
    /// True while they whistle; `hz` is the pitch. One look that fails in between does not break a run.
    fn hear(&mut self, db: &[f32], tick: u64) -> bool {
        let hz = tone(db);
        if hz > 0.0 {
            self.run += 1;
            self.miss = 0;
            self.hz = hz;
            if self.run >= ON && !self.on {
                self.on = true;
                self.starts = self.starts.wrapping_add(1);
                self.began = tick;
            }
        } else {
            self.miss += 1;
            if self.miss >= if self.on { OFF } else { 2 } {
                self.run = 0;
                self.on = false;
            }
        }
        self.on
    }

    fn rest(&mut self) {
        self.run = 0;
        self.miss = 0;
        self.on = false;
    }

    /// One look at their newest sound. `bars`: their ring's bars; `sound`: the samples and when they arrived.
    fn listen(&mut self, sound: Option<(&[f32; LOOK], Instant)>, bars: &[f32; HALF], muted: bool, tick: u64) {
        let awake = bars.iter().any(|l| *l > AWAKE);
        let Some((x, arrived)) = sound.filter(|_| !muted && awake) else { return self.rest() };
        if self.heard == Some(arrived) {
            return self.rest(); // the same instant again: the sound stands still, nothing new to hear
        }
        self.heard = Some(arrived);
        self.hear(&spectrum(x), tick);
    }
}

/// What the window draws of one person's ring.
#[derive(Clone, Copy, Default)]
pub struct Ring {
    pub lvl: [f32; HALF],
    pub avg: f32,
}

/// Whether someone whistles, how high, and how many of their whistles began so far (so that the
/// window misses none, however short, when it draws less often than this clock looks).
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Whistle {
    pub on: bool,
    pub hz: f32,
    pub starts: u32,
    /// The look (`Levels::tick`) at which the newest of them began: a window that was away for long
    /// (minimised) sends no birds for an old whistle.
    pub began: u64,
}

/// The newest look, for the window.
#[derive(Clone, Default)]
pub struct Levels {
    /// identity -> their ring
    pub rings: HashMap<String, Ring>,
    pub whistles: HashMap<String, Whistle>,
    /// The header ring: the loudest unmuted voice per band, and how far the outer ring has turned.
    pub logo: LogoLive,
    /// Counts the looks.
    pub tick: u64,
}

pub type Shared = Arc<Mutex<Levels>>;

/// What the looks keep between them.
#[derive(Default)]
struct Looks {
    meters: HashMap<String, Meter>,
    ears: HashMap<String, Ear>,
    spin: f32,
    tick: u64,
}

impl Looks {
    /// One look at everyone. `people`: (identity, is it you, muted). Returns what the window draws.
    fn look(&mut self, people: &[(String, bool, bool)], sound: &Sound, t: f32) -> Levels {
        self.tick += 1;
        // each sound as the page's analyser would hold it at this moment (audio::Tail::newest_at)
        let now = Instant::now();
        let own_level = sound.own_level.lock().map(|l| *l).unwrap_or(0.0);
        let mut out = Levels { tick: self.tick, ..Default::default() };
        if let Ok(heard) = sound.heard.lock() {
            for (identity, me, muted) in people {
                let m = self.meters.entry(identity.clone()).or_default();
                let tail = heard.get(identity).filter(|t| t.fresh());
                if *muted {
                    *m = Meter::default();
                } else if *me {
                    // your own microphone as it is sent; only its loudness where the engine hands over no samples
                    match audio::own_at::<FFT>(now) {
                        Some((x, _)) => m.hear(&x),
                        None => m.own(own_level, t),
                    }
                } else {
                    match tail {
                        Some(tail) => m.hear(&tail.newest_at::<FFT>(now)),
                        None => m.fade(),
                    }
                }
                // whistles: a finer look at the same sound, in step with the rings, at the page's pace
                let ear = self.ears.entry(identity.clone()).or_default();
                if self.tick % WHISTLE_EVERY == 0 {
                    let own;
                    let sound = if *me {
                        own = audio::own_at::<LOOK>(now);
                        own.as_ref().map(|(x, at)| (x, *at))
                    } else {
                        own = tail.map(|t| (t.newest_at::<LOOK>(now), t.last));
                        own.as_ref().map(|(x, at)| (x, *at))
                    };
                    ear.listen(sound, &m.lvl, *muted, self.tick);
                }
                out.rings.insert(identity.clone(), Ring { lvl: m.lvl, avg: m.avg() });
                out.whistles.insert(identity.clone(), Whistle { on: ear.on, hz: ear.hz, starts: ear.starts, began: ear.began });
            }
        }
        self.meters.retain(|id, _| people.iter().any(|p| &p.0 == id));
        self.ears.retain(|id, _| people.iter().any(|p| &p.0 == id));
        // the header ring: per band the loudest unmuted voice
        let mut room = [0.0f32; HALF];
        for (identity, _, _) in people.iter().filter(|p| !p.2) {
            if let Some(m) = self.meters.get(identity) {
                for (r, l) in room.iter_mut().zip(m.lvl.iter()) {
                    *r = r.max(*l);
                }
            }
        }
        let avg = room.iter().sum::<f32>() / HALF as f32;
        self.spin = (self.spin + avg * 0.8 * PAGE_LOOKS as f32 / LOOKS as f32) % 360.0; // ~15 degrees a second at a normal speaking level
        out.logo = LogoLive { lvl: room, avg, spin: self.spin };
        out
    }
}

/// Is there anything in `new` the window has not drawn with `old`? (Stillness needs no frame.)
fn moved(old: &Levels, new: &Levels) -> bool {
    let near = |a: f32, b: f32| (a - b).abs() < 0.0005;
    old.rings.len() != new.rings.len()
        || new.rings.iter().any(|(id, r)| old.rings.get(id).map(|o| !r.lvl.iter().zip(o.lvl.iter()).all(|(a, b)| near(*a, *b))).unwrap_or(true))
        || new.whistles.iter().any(|(id, w)| old.whistles.get(id) != Some(w))
        || !near(old.logo.spin, new.logo.spin)
}

/// How the clock and the window kept pace, for the log (what a tester's log tells about the rings).
#[derive(Default)]
pub struct Pace {
    pub looks: u64,
    /// Looks that changed something and asked the window for a frame.
    pub asked: u64,
    /// The latest a look came after its time, in ms.
    pub late_ms: f32,
    /// Frames in which the window drew a look it had not drawn before (the window counts these).
    pub drawn: u64,
    pub since: Option<Instant>,
}

pub static PACE: Mutex<Pace> = Mutex::new(Pace { looks: 0, asked: 0, late_ms: 0.0, drawn: 0, since: None });

/// One line for the log about a stay in a room: did the rings keep the page's pace on this computer?
pub fn pace_line() -> Option<String> {
    let p = PACE.lock().ok()?;
    let secs = p.since?.elapsed().as_secs_f32();
    (p.looks > 0 && secs > 0.5).then(|| {
        format!(
            "rings: {} looks in {:.0} s ({:.1} a second, the latest {:.0} ms after its time); {} moved something, the window drew {} new looks",
            p.looks, secs, p.looks as f32 / secs, p.late_ms, p.asked, p.drawn
        )
    })
}

/// Starts the clock for one stay in a room; it ends when `stop` is set, and leaves nothing behind.
pub fn start(state: session::Shared, sound: Arc<Sound>, out: Shared, ctx: egui::Context, stop: Arc<AtomicBool>) {
    let spawned = std::thread::Builder::new().name("levels".into()).spawn(move || {
        let mut looks = Looks::default();
        let started = Instant::now();
        let mut due = started;
        if let Ok(mut p) = PACE.lock() {
            *p = Pace { since: Some(started), ..Default::default() };
        }
        while !stop.load(Ordering::Relaxed) {
            let late = due.elapsed().as_secs_f32() * 1000.0;
            let people: Vec<(String, bool, bool)> = state.lock().map(|s| s.people.iter().map(|p| (p.identity.clone(), p.me, p.muted)).collect()).unwrap_or_default();
            let new = looks.look(&people, &sound, started.elapsed().as_secs_f32());
            let ask = match out.lock() {
                Ok(mut shown) => {
                    let ask = moved(&shown, &new);
                    *shown = new;
                    ask
                }
                Err(_) => false,
            };
            if ask {
                // one frame, not egui's two for a plain request: nothing here needs a second pass
                ctx.request_repaint_after(Duration::from_nanos(1));
            }
            if let Ok(mut p) = PACE.lock() {
                p.looks += 1;
                p.asked += ask as u64;
                p.late_ms = p.late_ms.max(late);
            }
            due += TICK;
            match due.checked_duration_since(Instant::now()) {
                Some(wait) => std::thread::sleep(wait),
                // more than a look behind (the computer slept, the thread was held): from now on again
                None if due.elapsed() > TICK => due = Instant::now(),
                None => {}
            }
        }
        if let Ok(mut shown) = out.lock() {
            *shown = Levels::default();
        }
        ctx.request_repaint();
    });
    if let Err(e) = spawned {
        log::error!("the rings' clock did not start: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(f: impl Fn(f32) -> f32) -> [f32; LOOK] {
        std::array::from_fn(|i| f(i as f32 / 48_000.0))
    }

    #[test]
    fn a_pure_tone_is_a_whistle_and_a_voice_is_not() {
        let whistle = sound(|t| 0.2 * (2.0 * PI * 1800.0 * t).sin());
        let hz = tone(&spectrum(&whistle));
        assert!((hz - 1800.0).abs() < 60.0, "heard {hz} Hz");
        // a voice: its energy is spread over its harmonics
        let voice = sound(|t| (1..=20).map(|h| (2.0 * PI * 150.0 * h as f32 * t).sin() / h as f32).sum::<f32>() * 0.1);
        assert_eq!(tone(&spectrum(&voice)), 0.0);
        // too low for a whistle, and too faint
        assert_eq!(tone(&spectrum(&sound(|t| 0.2 * (2.0 * PI * 300.0 * t).sin()))), 0.0);
        assert_eq!(tone(&spectrum(&sound(|t| 0.0002 * (2.0 * PI * 1800.0 * t).sin()))), 0.0);
    }

    #[test]
    fn three_looks_start_a_whistle_and_one_miss_does_not_end_it() {
        let whistle = spectrum(&sound(|t| 0.2 * (2.0 * PI * 2000.0 * t).sin()));
        let quiet = spectrum(&sound(|_| 0.0));
        let mut ear = Ear::default();
        for i in 1..=3 {
            assert_eq!(ear.hear(&whistle, i), i >= 3);
        }
        assert_eq!((ear.starts, ear.began), (1, 3));
        assert!(ear.hear(&quiet, 4));
        assert!(ear.hear(&whistle, 5));
        for i in 0..4 {
            assert!(ear.hear(&quiet, 6 + i));
        }
        assert!(!ear.hear(&quiet, 10));
        // two good looks with a gap of two are no whistle; the next whistle counts as a new one
        ear.hear(&whistle, 11);
        ear.hear(&quiet, 12);
        ear.hear(&quiet, 13);
        assert!(!ear.hear(&whistle, 14));
        ear.hear(&whistle, 15);
        assert!(ear.hear(&whistle, 16));
        assert_eq!((ear.starts, ear.began), (2, 16));
    }

    /// A quiet whistle counts since the quicker rule (down to -62 dB of tone, before -55), a fainter
    /// one still does not; and a tone with a tenth of its energy elsewhere is no whistle (92 % pure).
    #[test]
    fn how_quiet_and_how_pure_a_whistle_may_be() {
        let level = |amp: f32| tone(&spectrum(&sound(|t| amp * (2.0 * PI * 1800.0 * t).sin())));
        assert!(level(0.006) > 0.0, "a tone at about -58 dB must count");
        assert_eq!(level(0.002), 0.0, "a tone at about -67 dB must not count");
        // 91 % of the energy in the tone, 9 % in a second one far off
        let mixed = sound(|t| 0.2 * (2.0 * PI * 1800.0 * t).sin() + 0.2 * (0.09f32 / 0.91).sqrt() * (2.0 * PI * 5000.0 * t).sin());
        assert_eq!(tone(&spectrum(&mixed)), 0.0);
        let nearly = sound(|t| 0.2 * (2.0 * PI * 1800.0 * t).sin() + 0.2 * (0.05f32 / 0.95).sqrt() * (2.0 * PI * 5000.0 * t).sin());
        assert!(tone(&spectrum(&nearly)) > 0.0);
    }

    /// The bars against the page's own formula, worked out by hand for one steady tone: 1 kHz at a
    /// tenth of full scale lands in the analyser's bin 5 (187.5 Hz each), which is bar 6 of 20
    /// (bin = 1 + round((k / 19) ^ 1.7 * 39)), and after many looks the smoothing has settled.
    #[test]
    fn a_steady_tone_lights_the_bar_of_its_band_as_the_page_does() {
        let x: [f32; FFT] = std::array::from_fn(|i| 0.1 * (2.0 * PI * 937.5 * i as f32 / 48_000.0).sin());
        let mut m = Meter::default();
        for _ in 0..200 {
            m.hear(&x);
        }
        // a sine of amplitude A exactly on a bin, through the Blackman window (its mean is 0.42): |X| = A * 0.42 / 2
        let db = 20.0 * (0.1f32 * 0.42 / 2.0).log10();
        let byte = (255.0 / 70.0 * (db + 100.0)).floor();
        let want = (byte / 255.0 - 0.2) / 0.8;
        let bar = (0..HALF).find(|k| 1 + ((*k as f32 / 19.0).powf(1.7) * 39.0).round() as usize == 5).expect("no bar for bin 5");
        assert!((m.lvl[bar] - want).abs() < 0.01, "bar {bar} is at {:.3}, the page's formula gives {want:.3}", m.lvl[bar]);
        // and it falls as the page's does once the sound is gone: to 0.84 of itself in a 30th of a second
        let before = m.lvl[bar];
        for _ in 0..LOOKS / PAGE_LOOKS {
            m.fade();
        }
        assert!((m.lvl[bar] - before * 0.84).abs() < 1e-5);
        // the smoothing too: after a 30th of a second of silence a bin keeps 0.7 of itself, as the page's analyser
        let was = m.smooth[5];
        for _ in 0..LOOKS / PAGE_LOOKS {
            m.hear(&[0.0; FFT]);
        }
        assert!((m.smooth[5] - was * 0.7).abs() < was * 1e-4);
    }

    /// The clock keeps its pace by itself: 60 looks a second with nobody drawing, each near its time.
    #[test]
    fn the_clock_looks_sixty_times_a_second() {
        let state: session::Shared = Arc::new(Mutex::new(session::State::default()));
        if let Ok(mut s) = state.lock() {
            s.people = vec![session::Person { identity: "a".into(), name: "A".into(), me: false, speaking: false, muted: false, protected: false }];
        }
        let (sound, out, stop) = (Arc::new(Sound::default()), Shared::default(), Arc::new(AtomicBool::new(false)));
        start(state, sound, out.clone(), egui::Context::default(), stop.clone());
        std::thread::sleep(Duration::from_millis(1000));
        let looks = out.lock().map(|l| l.tick).unwrap_or(0);
        stop.store(true, Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(80));
        let late = PACE.lock().map(|p| p.late_ms).unwrap_or(0.0);
        println!("{looks} looks in a second, the latest {late:.1} ms after its time");
        assert!((LOOKS as u64 - 5..=LOOKS as u64 + 2).contains(&looks), "{looks} looks in a second");
        assert_eq!(out.lock().map(|l| l.tick).unwrap_or(1), 0, "the clock left its last look behind");
    }
}
