//! The room's two sounds, the owner's own files (sounds/make.py; site/plopp-join.wav, plopp-leave.wav):
//! a plop when someone joins the room you are in, the same plop backwards when someone leaves, and the
//! plop of a join notification while you are outside the room.
//!
//! In the room they play at 0.6 of their level, as in the page; the notification's plays as it is, as
//! in the current Windows app. They go through Windows' own player (PlaySound), not through the sound
//! engine, so the engine's echo canceller does not know them: the room mutes what the microphone sends
//! for as long as a plop takes to come out and die away (session.rs, the page's sfxGate).
//!
//! Only Windows plays them. The Linux build (bench pictures and tests) only logs them: no test sound
//! goes through this machine's loudspeakers.
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Plop {
    /// Someone joined the room you are in.
    Join,
    /// Someone left it.
    Leave,
    /// "<name> Joined", while you are outside the room.
    #[cfg_attr(not(windows), allow(dead_code))]
    Notify,
    /// A call rings for you while you are in a room: the ring once (session.rs plays it every 7 s there).
    Ring,
}

/// How long a plop sounds (both files: 0.119 s).
pub const LENGTH: Duration = Duration::from_millis(119);
/// How long the ring sounds once (assets/ring.wav: 2.8 s since 2026-11-24 ~22:28, the owner's new ring, the
/// Chopin line on his join pop; it was 2.4 s). In a room the microphone stays silent this long plus the gate's
/// tail; a unit test checks it against the file.
pub const RING_LENGTH: Duration = Duration::from_millis(2800);

/// The ring of a call sounds now (Windows' player plays one sound at a time: a plop would end it).
static RINGING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `gain`: 1 is the file as it is. In the room the plops follow the volume slider (session.rs).
pub fn play(which: Plop, gain: f32) {
    if RINGING.load(std::sync::atomic::Ordering::Relaxed) {
        log::info!("plop: {which:?} (not played: a call rings)");
        return;
    }
    log::info!("plop: {which:?}{}", if gain > 0.0 { "" } else { " (volume is at 0: silent)" });
    if gain > 0.0 {
        os::play(which, gain);
    }
}

/// The ring of a call (CALLS.md; sounds/ring.wav, made by sounds/make_ring.py), looped while it rings, or
/// stopped. Outside a room only: in a room the loop would reach the others through the microphone, so the
/// room plays it once every 7 s instead, with the microphone silent meanwhile (session.rs, Plop::Ring).
pub fn ring(on: bool) {
    let was = RINGING.swap(on, std::sync::atomic::Ordering::Relaxed);
    if was != on {
        log::info!("ring: {}", if on { "on" } else { "off" });
        os::ring(on);
    }
}

#[cfg(not(windows))]
mod os {
    pub fn play(_: super::Plop, _: f32) {}
    pub fn ring(_: bool) {}
}

#[cfg(windows)]
mod os {
    use std::{collections::HashMap, sync::Mutex};

    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_LOOP, SND_MEMORY, SND_NODEFAULT};

    use super::Plop;

    static JOIN: &[u8] = include_bytes!("../../assets/plopp-join.wav");
    static LEAVE: &[u8] = include_bytes!("../../assets/plopp-leave.wav");
    static RING: &[u8] = include_bytes!("../../assets/ring.wav");

    pub fn ring(on: bool) {
        unsafe {
            if on {
                PlaySoundW(RING.as_ptr() as _, std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_LOOP | SND_NODEFAULT);
            } else {
                PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0); // whatever plays stops
            }
        }
    }

    /// A copy of a 16-bit WAV file with every sample at `gain` of its level.
    fn quieter(wav: &[u8], gain: f32) -> Vec<u8> {
        let mut out = wav.to_vec();
        // the chunks after "RIFF....WAVE": find "data"
        let mut at = 12;
        while at + 8 <= out.len() {
            let size = u32::from_le_bytes([out[at + 4], out[at + 5], out[at + 6], out[at + 7]]) as usize;
            if &out[at..at + 4] == b"data" {
                let end = (at + 8 + size).min(out.len());
                for s in out[at + 8..end].chunks_exact_mut(2) {
                    let v = (i16::from_le_bytes([s[0], s[1]]) as f32 * gain).round() as i16;
                    s.copy_from_slice(&v.to_le_bytes());
                }
                break;
            }
            at += 8 + size + (size & 1);
        }
        out
    }

    pub fn play(which: Plop, gain: f32) {
        // one copy per sound and loudness, kept for the program's life: Windows plays it after this returns
        static MADE: Mutex<Option<HashMap<(u8, u8), &'static [u8]>>> = Mutex::new(None);
        let (file, kind) = match which {
            Plop::Leave => (LEAVE, 1u8),
            Plop::Ring => (RING, 2u8),
            Plop::Join | Plop::Notify => (JOIN, 0u8),
        };
        let step = (gain.clamp(0.0, 1.0) * 100.0).round() as u8;
        let sound: &'static [u8] = if step >= 100 {
            file
        } else {
            let Ok(mut made) = MADE.lock() else { return };
            *made.get_or_insert_with(HashMap::new).entry((kind, step)).or_insert_with(|| Box::leak(quieter(file, step as f32 / 100.0).into_boxed_slice()))
        };
        // from memory, without waiting for its end, and nothing at all if it cannot be played
        unsafe { PlaySoundW(sound.as_ptr() as _, std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
    }
}

#[cfg(test)]
mod tests {
    use super::RING_LENGTH;

    /// How long a plain PCM WAV lasts: its "data" chunk over the byte rate in its "fmt " chunk.
    fn wav_seconds(b: &[u8]) -> f64 {
        assert!(b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WAVE", "not a WAV file");
        let (mut i, mut byte_rate, mut data) = (12usize, 0u32, 0u32);
        while i + 8 <= b.len() {
            let len = u32::from_le_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
            match &b[i..i + 4] {
                b"fmt " => byte_rate = u32::from_le_bytes([b[i + 16], b[i + 17], b[i + 18], b[i + 19]]),
                b"data" => data = len as u32,
                _ => {}
            }
            i += 8 + len + (len & 1);
        }
        assert!(byte_rate > 0 && data > 0, "no fmt or data chunk");
        data as f64 / byte_rate as f64
    }

    /// The microphone gate in a room lasts RING_LENGTH: it must be the ring file's real length (the owner's new
    /// ring of 2026-11-24 made it 2.8 s; 2.4 s before).
    #[test]
    fn the_ring_length_is_the_ring_files_length() {
        let s = wav_seconds(include_bytes!("../../assets/ring.wav"));
        assert!((s - RING_LENGTH.as_secs_f64()).abs() < 0.05, "assets/ring.wav lasts {s:.3} s, RING_LENGTH says {RING_LENGTH:?}");
    }
}
