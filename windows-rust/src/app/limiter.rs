//! The volume above 50 % and a limiter for everything the app plays (0.6.10; Gianson, 2026-11-25:
//! «Yes, build 0.6.10», after Voice Room Research had measured the clipping). The same limiter as the
//! Android app's `PlayoutLimiter` (2.21, Bird's), so the two native apps sound alike.
//!
//! Up to 0.6.9 the volume went straight into WebRTC's volume for each voice, 0 to 2. WebRTC multiplies
//! each voice by it and saturates at full scale (`AudioFrameOperations::ScaleWithSat`) before the voices
//! are mixed, so a loud syllable at 100 % came out cut flat. On Research's bench a voice 3 dB louder
//! than its speech clipped at 100 %, and one 6 dB louder from 75 % (peaks of +5 dBFS at 100 %). Now each
//! voice gets at most its own level (WebRTC's volume no higher than 1). The boost is applied here, to
//! the mixed sound just before the loudspeaker, followed by a limiter: no sample goes above [`CEILING`]
//! (about -1 dBFS). A peak lowers the gain at once, and the gain comes back with a time constant of
//! [`RELEASE_S`]. It runs as WebRTC's render pre-processor (`voiceroom_set_playout_hook`), so the echo
//! canceller gets the same limited sound as its reference, and what comes out of it is what plays.
//!
//! WebRTC hands over 10 ms at a time, and each block is complete before any of it plays. So the gain can
//! already be down when a peak comes, without adding delay. The block is cut into [`PIECES`] pieces of
//! about 1 ms:
//! - Each piece gets the gain that keeps its loudest sample under the ceiling.
//! - The gain glides linearly from one piece boundary to the next: down within the piece before a peak,
//!   up at the release rate.
//! - A boundary is never above the gain either of its two pieces allows, so a glide never takes a sample
//!   over the ceiling.
//! - Only a peak in a block's first piece meets a gain that steps down at the block's start.
//!
//! Below the ceiling nothing changes but the boost: at 50 % the sound passes sample for sample as it is.
//!
//! Two small differences from Android's limiter:
//! - It works on every channel, with one gain for all of them. On a computer WebRTC hands over the
//!   loudspeaker's two channels (see `audio::on_playout`); Android's playout is mono.
//! - When the volume changes, the boost glides to its new value over one block instead of stepping at
//!   the block's start.
//!
//! WebRTC works on the sound at its echo canceller's rate (32 kHz with most microphones) and brings it
//! back to the loudspeaker's rate after. There a peak can land a little above the ceiling, between the
//! samples the limiter saw (-0.98 dBFS at most in the tests): the ceiling's 1 dB below full scale is for
//! that.

/// About -1 dBFS on the 16-bit scale WebRTC's processing works in (32768 x 10^(-1/20) = 29204.6), as
/// on Android.
pub const CEILING: f32 = 29204.0;
/// How fast the gain comes back after a peak: to within 1/e of the way in this many seconds.
pub const RELEASE_S: f64 = 0.15;
/// Pieces per block: about 1 ms each.
pub const PIECES: usize = 10;
/// The most the volume boosts: its 100 %.
pub const MAX_BOOST: f32 = 2.0;
/// Full scale on the 16-bit scale: what 0.6.9 cut a boosted sample to.
const FULL: f32 = 32767.0;

/// What one block looked like, for the test aid's log (`VOICEROOM_PLAYOUT_LOG`).
#[derive(Clone, Copy, Debug)]
pub struct Stats {
    /// The loudest sample as it leaves, on the 16-bit scale.
    pub peak: f32,
    /// The lowest gain the limiter used (1: it did nothing).
    pub least_gain: f32,
    /// Samples above the ceiling after the boost, before the limiter: what it caught.
    pub over_ceiling: usize,
    /// Samples above full scale after the boost: what 0.6.9 cut flat.
    pub over_full: usize,
    /// Samples the last safety net had to cut to the ceiling: 0 unless the gain itself was wrong.
    pub clamped: usize,
}

pub struct Limiter {
    /// The gain at the end of the last block, where the next one starts.
    g: f32,
    /// The boost the last block ended with.
    boost: f32,
}

impl Limiter {
    pub const fn new() -> Self {
        Limiter { g: 1.0, boost: 1.0 }
    }

    /// A fresh start (another rate): no gain held from an earlier sound.
    pub fn reset(&mut self) {
        self.g = 1.0;
    }

    /// One block, in place. `channels` hold one block each (10 ms at `rate`), on the 16-bit scale. The
    /// block is boosted by `boost` (1 to [`MAX_BOOST`]), then limited, every channel by the same gain.
    pub fn process(&mut self, channels: &mut [&mut [f32]], rate: i32, boost: f32) -> Stats {
        let mut st = Stats { peak: 0.0, least_gain: 1.0, over_ceiling: 0, over_full: 0, clamped: 0 };
        let frames = channels.iter().map(|c| c.len()).min().unwrap_or(0);
        if frames == 0 {
            return st;
        }
        let to = if boost.is_finite() { boost.clamp(0.0, MAX_BOOST) } else { 1.0 };
        let from = std::mem::replace(&mut self.boost, to);
        // the boost, gliding from the last block's to this one's (no glide: a plain multiplication)
        let glide = (to - from) / frames as f32;
        for ch in channels.iter_mut() {
            for (i, s) in ch[..frames].iter_mut().enumerate() {
                *s *= from + glide * (i + 1) as f32;
            }
        }
        let pieces = PIECES.min(frames);
        let len = frames / pieces; // the last piece also takes the remainder
        let end = |k: usize| if k == pieces - 1 { frames } else { (k + 1) * len };
        let mut allow = [1.0f32; PIECES];
        for (k, allowed) in allow.iter_mut().enumerate().take(pieces) {
            let mut peak = 0.0f32;
            for ch in channels.iter() {
                for s in &ch[k * len..end(k)] {
                    let a = s.abs();
                    peak = peak.max(a);
                    st.over_ceiling += (a > CEILING) as usize;
                    st.over_full += (a > FULL) as usize;
                }
            }
            if peak > CEILING {
                *allowed = CEILING / peak;
            }
        }
        // how far the gain may rise towards 1 over one piece
        let up = (1.0 - (-(len as f64) / rate.max(1) as f64 / RELEASE_S).exp()) as f32;
        let mut bound = [1.0f32; PIECES + 1];
        bound[0] = self.g.min(allow[0]);
        for k in 1..=pieces {
            let prev = bound[k - 1];
            let mut x = (prev + (1.0 - prev) * up).min(allow[k - 1]);
            if k < pieces {
                x = x.min(allow[k]);
            }
            bound[k] = x;
        }
        for k in 0..pieces {
            let (from, to) = (k * len, end(k));
            let a = bound[k];
            let step = (bound[k + 1] - a) / (to - from) as f32;
            for ch in channels.iter_mut() {
                for (j, s) in ch[from..to].iter_mut().enumerate() {
                    let v = *s * (a + step * j as f32);
                    st.clamped += (v.abs() > CEILING + 0.5) as usize; // more than rounding
                    *s = v.clamp(-CEILING, CEILING);
                    st.peak = st.peak.max(s.abs());
                }
            }
        }
        st.least_gain = bound[..=pieces].iter().fold(1.0f32, |m, b| m.min(*b));
        self.g = bound[pieces];
        st
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn sine(hz: f64, amp: f64, rate: i32, n: usize) -> Vec<f32> {
        (0..n).map(|i| (amp * (TAU * hz * i as f64 / rate as f64).sin()) as f32).collect()
    }

    /// `input` (one channel) through a limiter in 10 ms blocks at `rate`, the volume at `boost` since
    /// before the sound came. Also the lowest gain of each block. The safety net never has to cut: the
    /// gain alone keeps the sound under the ceiling.
    fn run(input: &[f32], rate: i32, boost: f32) -> (Vec<f32>, Vec<f32>) {
        let mut l = Limiter::new();
        l.boost = boost;
        let per = (rate / 100) as usize;
        let (mut out, mut gains) = (Vec::with_capacity(input.len()), Vec::new());
        for block in input.chunks(per) {
            let mut b = block.to_vec();
            let st = l.process(&mut [&mut b[..]], rate, boost);
            assert_eq!(st.clamped, 0, "{rate} Hz, block {}: the safety net cut {} samples", gains.len(), st.clamped);
            gains.push(st.least_gain);
            out.extend_from_slice(&b);
        }
        (out, gains)
    }

    fn rms(x: &[f32]) -> f64 {
        (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
    }

    /// How much of `x` is a sine of `hz` (0 to 1 of its energy), at the sample rate `rate`.
    fn share(x: &[f32], hz: f64, rate: f64) -> f64 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (n, v) in x.iter().enumerate() {
            let a = TAU * hz * n as f64 / rate;
            re += *v as f64 * a.cos();
            im += *v as f64 * a.sin();
        }
        let n = x.len() as f64;
        2.0 * (re * re + im * im) / (n * n) / rms(x).powi(2).max(1e-30)
    }

    /// Quiet sound at 100 % comes out exactly twice as loud, and at 75 % one and a half times: the
    /// limiter does nothing below its ceiling (Android's bench: -45.27 to -39.25 dBFS).
    #[test]
    fn quiet_sound_is_boosted_exactly() {
        let x = sine(440.0, 2000.0, 48_000, 48_000);
        for boost in [2.0f32, 1.5] {
            let (out, gains) = run(&x, 48_000, boost);
            assert!(out.iter().zip(&x).all(|(o, i)| *o == *i * boost), "boost {boost}: not exactly the boost");
            assert!(gains.iter().all(|g| *g == 1.0));
        }
    }

    /// At 50 % (and below, where WebRTC turns each voice down) the sound passes sample for sample.
    #[test]
    fn at_fifty_percent_the_sound_passes_as_it_is() {
        let x = sine(1000.0, 29_000.0, 48_000, 48_000);
        let (out, _) = run(&x, 48_000, 1.0);
        assert_eq!(out, x);
    }

    /// Nothing leaves above the ceiling, at every rate WebRTC processes at, whatever comes: a tone at
    /// full scale boosted twice, hiss at full scale in bursts that start anywhere, and single clicks at
    /// every place within a block, also right at its start.
    #[test]
    fn nothing_goes_over_the_ceiling() {
        for rate in [48_000, 32_000, 16_000, 8_000] {
            let per = (rate / 100) as usize;
            let tone = sine(97.0, 32_767.0, rate, rate as usize);
            let mut seed = 7u32;
            let mut rnd = move || {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / 8_388_608.0 - 1.0
            };
            let mut bursts = vec![0.0f32; rate as usize * 2];
            let mut at = 0usize;
            while at < bursts.len() {
                let start = at + (rnd().abs() * 3.0 * per as f32) as usize; // silence, up to 30 ms
                let len = 1 + (rnd().abs() * 4.0 * per as f32) as usize; // a burst, up to 40 ms
                for s in bursts.iter_mut().skip(start).take(len) {
                    *s = rnd() * 32_767.0;
                }
                at = start + len;
            }
            let mut clicks = vec![0.0f32; per * 2 * per];
            for i in 0..per {
                clicks[2 * per * i + per + i] = if i % 2 == 0 { 32_767.0 } else { -32_768.0 };
            }
            for (what, x) in [("tone", &tone), ("bursts", &bursts), ("clicks", &clicks)] {
                for boost in [2.0f32, 1.0] {
                    let (out, _) = run(x, rate, boost);
                    let peak = out.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                    assert!(peak <= CEILING, "{rate} Hz, {what} at {boost}x: a sample at {peak}");
                }
            }
        }
    }

    /// A steady loud tone at 100 % (it would peak at +4 dBFS) is turned down to the ceiling and stays
    /// one tone. 0.6.9 cut its tops flat, which adds overtones.
    #[test]
    fn a_loud_tone_is_turned_down_not_cut() {
        let rate = 48_000;
        let x = sine(440.0, 26_000.0, rate, rate as usize);
        let (out, _) = run(&x, rate, 2.0);
        let settled = &out[rate as usize / 10..];
        let peak = settled.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let part = share(settled, 440.0, rate as f64);
        let cut: Vec<f32> = x[rate as usize / 10..].iter().map(|v| (v * 2.0).clamp(-FULL, FULL)).collect();
        let cut_part = share(&cut, 440.0, rate as f64);
        println!("a 440 Hz tone at -2 dBFS, 100 %: peak {:.2} dBFS, {:.4} % that tone (cut flat as in 0.6.9: {:.2} %)",
            20.0 * (peak as f64 / 32768.0).log10(), part * 100.0, cut_part * 100.0);
        assert!(peak <= CEILING && peak > CEILING * 0.99, "peak {peak}");
        assert!(part > 0.9999, "the limited tone is {:.4} % that tone", part * 100.0);
        assert!(cut_part < 0.99);
    }

    /// After a loud stretch the gain comes back with the release: about 1/e of the way left after
    /// 150 ms, nearly all of it after 600 ms.
    #[test]
    fn the_gain_comes_back_with_the_release() {
        let rate = 48_000;
        let mut x = sine(300.0, 30_000.0, rate, rate as usize / 20); // 50 ms loud
        let quiet_from = x.len();
        x.extend(sine(300.0, 1_000.0, rate, rate as usize)); // then 1 s quiet
        let (_, gains) = run(&x, rate, 2.0);
        let low = gains[..5].iter().fold(1.0f32, |m, g| m.min(*g));
        let want_low = CEILING / (2.0 * 30_000.0);
        assert!((low - want_low).abs() < 0.01, "the loud stretch got {low}, wants {want_low}");
        // the lowest gain of a block is the one at its start
        let at = |ms: usize| gains[(quiet_from / 480) + ms / 10] as f64;
        let expect = |ms: f64| 1.0 - (1.0 - want_low as f64) * (-(ms / 1000.0) / RELEASE_S).exp();
        for ms in [150usize, 300, 600] {
            println!("{ms} ms after the loud stretch: gain {:.3}, wanted {:.3}", at(ms), expect(ms as f64));
            assert!((at(ms) - expect(ms as f64)).abs() < 0.02, "{ms} ms after: gain {:.3}", at(ms));
        }
    }

    /// Two channels get one gain: a loud left and a right at a tenth of it keep that proportion. On its
    /// own the right one would have been doubled.
    #[test]
    fn every_channel_gets_the_same_gain() {
        let rate = 48_000;
        let left = sine(500.0, 30_000.0, rate, rate as usize / 2);
        let right: Vec<f32> = left.iter().map(|v| v * 0.1).collect();
        let mut l = Limiter::new();
        l.boost = 2.0;
        for (a, b) in left.chunks(480).zip(right.chunks(480)) {
            let (mut a, mut b) = (a.to_vec(), b.to_vec());
            l.process(&mut [&mut a[..], &mut b[..]], rate, 2.0);
            for (x, y) in a.iter().zip(&b) {
                assert!((y - 0.1 * x).abs() <= 0.002 * x.abs() + 0.01, "left {x}, right {y}");
            }
        }
    }

    /// When the volume moves, the boost glides over one block: no step at the block's start.
    #[test]
    fn a_changed_volume_glides() {
        let x = sine(440.0, 3_000.0, 48_000, 960);
        let mut l = Limiter::new();
        let mut a = x[..480].to_vec();
        l.process(&mut [&mut a[..]], 48_000, 2.0);
        for (i, (o, v)) in a.iter().zip(&x).enumerate() {
            let want = v * (1.0 + (i + 1) as f32 / 480.0);
            assert!((o - want).abs() <= 0.01, "sample {i}: {o}, wants {want}");
        }
        let mut b = x[480..].to_vec();
        l.process(&mut [&mut b[..]], 48_000, 2.0);
        assert!(b.iter().zip(&x[480..]).all(|(o, v)| *o == v * 2.0));
    }

    /// Short or odd blocks (fewer samples than pieces, a rate WebRTC does not use) do no harm.
    #[test]
    fn short_and_odd_blocks_do_no_harm() {
        let mut l = Limiter::new();
        for n in [1usize, 5, 9, 10, 11, 441] {
            let mut b: Vec<f32> = (0..n).map(|i| if i % 2 == 0 { 32_767.0 } else { -32_768.0 }).collect();
            let st = l.process(&mut [&mut b[..]], 44_100, 2.0);
            assert!(b.iter().all(|v| v.abs() <= CEILING), "{n} samples");
            assert_eq!((st.over_full, st.clamped), (n, 0));
        }
        assert_eq!(l.process(&mut [], 48_000, 2.0).peak, 0.0);
    }
}
