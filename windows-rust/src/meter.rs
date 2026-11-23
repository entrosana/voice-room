//! What arrives from one person: how loud, and which test tone dominates.
//! The bench's browser peers send pure tones from fake microphones; finding the right tone in
//! what this client decodes shows the sound was decrypted and decoded, not merely delivered.

/// Frequencies looked for (Hz): the bench's fake microphones use 440, 1000 and 1700; this
/// client's own test tone is 880.
pub const PROBES: [f64; 5] = [440.0, 880.0, 1000.0, 1320.0, 1700.0];

#[derive(Default, Clone)]
pub struct Meter {
    pub frames: u64,
    pub samples: u64,
    pub sample_rate: u32,
    energy: f64,             // sum of squares, samples scaled to -1..1
    tone: [f64; 5],          // of that energy, how much sits at each probe frequency
    block: Vec<f64>,
    /// 20 ms blocks measured so far.
    pub blocks: u32,
    /// Blocks in which one probe tone was clearly there: over a third of the block's energy, and audible.
    clear: [u32; 5],
    /// The number of the first such block (0 = the first 20 ms that arrived).
    pub first_clear: Option<u32>,
    /// The same per probe tone. Undecryptable sound decodes to noise that now and then looks like a
    /// tone for one block, anywhere; a client that started unencrypted would show its tone in the FIRST blocks.
    first_of: [Option<u32>; 5],
}

impl Meter {
    pub fn push(&mut self, data: &[i16], sample_rate: u32, channels: u32) {
        let ch = channels.max(1) as usize;
        if sample_rate == 0 || data.is_empty() {
            return;
        }
        if self.sample_rate != sample_rate {
            self.sample_rate = sample_rate;
            self.block.clear();
        }
        self.frames += 1;
        let size = (sample_rate / 50) as usize; // 20 ms: one audio frame as it travels
        for frame in data.chunks_exact(ch) {
            let x = frame.iter().map(|&s| s as f64).sum::<f64>() / ch as f64 / 32768.0;
            self.samples += 1;
            self.energy += x * x;
            self.block.push(x);
            if self.block.len() == size {
                let total: f64 = self.block.iter().map(|v| v * v).sum();
                for (i, f) in PROBES.iter().enumerate() {
                    let e = goertzel(&self.block, *f, sample_rate as f64);
                    self.tone[i] += e;
                    // clearly this tone: over a third of the block's energy (noise puts well under 1 %
                    // there), and louder than -50 dBFS
                    if total / size as f64 > 1e-5 && e > 0.35 * total {
                        self.clear[i] += 1;
                        self.first_clear.get_or_insert(self.blocks);
                        self.first_of[i].get_or_insert(self.blocks);
                    }
                }
                self.blocks += 1;
                self.block.clear();
            }
        }
    }

    pub fn seconds(&self) -> f64 {
        if self.sample_rate == 0 { 0.0 } else { self.samples as f64 / self.sample_rate as f64 }
    }

    /// Loudness over everything received, in dB relative to full scale; None if nothing came.
    pub fn rms_dbfs(&self) -> Option<f64> {
        if self.samples == 0 {
            return None;
        }
        let rms = (self.energy / self.samples as f64).sqrt();
        Some(20.0 * rms.max(1e-9).log10())
    }

    /// How many 20 ms blocks clearly held each probe tone, as "frequency in Hz" -> blocks.
    pub fn clear_tones(&self) -> std::collections::BTreeMap<String, u32> {
        PROBES.iter().zip(self.clear).filter(|(_, n)| *n > 0).map(|(f, n)| (format!("{f:.0}"), n)).collect()
    }

    /// The first block that clearly held each probe tone, as "frequency in Hz" -> block number.
    pub fn first_tones(&self) -> std::collections::BTreeMap<String, u32> {
        PROBES.iter().zip(self.first_of).filter_map(|(f, n)| n.map(|n| (format!("{f:.0}"), n))).collect()
    }

    /// The probe frequency holding most energy, and its share of all energy (0..1).
    pub fn dominant(&self) -> Option<(f64, f64)> {
        if self.energy <= 0.0 {
            return None;
        }
        let (i, e) = self.tone.iter().enumerate().fold((0, 0.0), |b, (i, &e)| if e > b.1 { (i, e) } else { b });
        Some((PROBES[i], (e / self.energy).min(1.0)))
    }
}

/// Energy of `x` at frequency `f`, in the same unit as the sum of squares: a pure tone at `f`
/// gives (almost) the block's whole energy.
fn goertzel(x: &[f64], f: f64, rate: f64) -> f64 {
    let w = 2.0 * std::f64::consts::PI * f / rate;
    let c = 2.0 * w.cos();
    let (mut s1, mut s2) = (0.0f64, 0.0f64);
    for &v in x {
        let s = v + c * s1 - s2;
        s2 = s1;
        s1 = s;
    }
    let power = s1 * s1 + s2 * s2 - c * s1 * s2;
    2.0 * power / x.len() as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(f: f64, amp: f64, n: usize) -> Vec<i16> {
        (0..n).map(|i| (amp * (2.0 * std::f64::consts::PI * f * i as f64 / 48000.0).sin() * 32767.0) as i16).collect()
    }

    #[test]
    fn finds_the_tone() {
        for f in [440.0, 1000.0, 1700.0] {
            let mut m = Meter::default();
            m.push(&tone(f, 0.3, 48000), 48000, 1);
            let (best, share) = m.dominant().unwrap();
            assert_eq!(best, f);
            assert!(share > 0.95, "share {share}");
            let db = m.rms_dbfs().unwrap();
            assert!((db - (-13.5)).abs() < 0.5, "level {db}"); // 0.3 amplitude sine = -13.5 dBFS
            assert_eq!(m.blocks, 50);
            assert_eq!(m.clear_tones().get(&format!("{f:.0}")), Some(&50));
            assert_eq!(m.first_clear, Some(0));
        }
    }

    #[test]
    fn silence_has_no_tone() {
        let mut m = Meter::default();
        m.push(&vec![0i16; 4800], 48000, 1);
        assert!(m.dominant().is_none());
        assert!(m.rms_dbfs().unwrap() < -100.0);
        assert!(m.clear_tones().is_empty());
    }

    #[test]
    fn one_frame_of_tone_in_noise_is_seen() {
        // 1 s of loud noise with a single 20 ms frame of the 880 Hz tone in it, not aligned to the blocks
        let mut x: u32 = 777;
        let mut sound: Vec<i16> = (0..48000).map(|_| { x = x.wrapping_mul(1664525).wrapping_add(1013904223); ((x >> 16) as i16) / 4 }).collect();
        let t = tone(880.0, 0.3, 960);
        sound[10_500..11_460].copy_from_slice(&t);
        let mut m = Meter::default();
        m.push(&sound, 48000, 1);
        assert!(m.clear_tones().get("880").copied().unwrap_or(0) >= 1, "{:?}", m.clear_tones());
        assert_eq!(m.clear_tones().len(), 1);
    }

    #[test]
    fn noise_is_not_a_tone() {
        // what decoding undecryptable frames gives: noise, no clear tone
        let mut m = Meter::default();
        let mut x: u32 = 12345;
        let noise: Vec<i16> = (0..48000).map(|_| { x = x.wrapping_mul(1664525).wrapping_add(1013904223); ((x >> 16) as i16) / 4 }).collect();
        m.push(&noise, 48000, 1);
        assert!(m.clear_tones().is_empty(), "{:?}", m.clear_tones());
    }
}
