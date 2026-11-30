//! Voice Room: native client prototype. No browser engine: LiveKit's Rust SDK with WebRTC
//! compiled into the program. Console only; the real client gets a window (see RESULT.md).
//!
//!   voiceroom selftest
//!   voiceroom devices
//!   voiceroom rooms --site URL
//!   voiceroom join  --site URL --name NAME [--password PW] [--room ID|NAME|LINKPART]
//!                   [--mic platform|tone|tone:HZ|tone:HZ:DBFS|none] [--mic-device N|ID|NAME] [--speaker-device N|ID|NAME]
//!                   [--aec on|off] [--ns on|off] [--agc on|off] [--bitrate BPS] [--seconds N] [--json]
//!
//! --mic platform  the real microphone and loudspeakers through WebRTC's own audio device module
//!                 (WASAPI on Windows), with echo cancellation, noise suppression and gain control
//! --mic tone      a test tone (880 Hz) instead of a microphone; no sound device is touched (bench tests).
//!                 tone:HZ another pitch, tone:HZ:DBFS with its peak at that level (else about -10.5 dBFS)
//! --mic file:WAV  a recording instead of a microphone, played round and round (48 kHz, one channel,
//!                 16 bit); no sound device is touched (bench tests)
//! --mic none      listen only
//! While joined: m + Enter mutes or unmutes the microphone, q + Enter leaves.
//!
//! Started WITHOUT a command (a double click on Windows) it runs a guided test instead: sound devices,
//! key check, then questions for a room to join. The window stays open until Enter, and everything shown
//! is also written to voiceroom-log.txt beside the program.

// shared with the app, which uses some parts this program does not
#[allow(dead_code)]
mod api;
mod engine;
mod keys;
mod meter;

use std::{
    collections::HashMap,
    io::Write,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

use anyhow::{anyhow, bail, Context, Result};
use futures_util::StreamExt;
use livekit::{
    prelude::*,
    webrtc::{
        audio_frame::AudioFrame,
        audio_source::{native::NativeAudioSource, AudioSourceOptions},
        audio_stream::native::NativeAudioStream,
        stats::RtcStats,
    },
};
use serde_json::{json, Map, Value};
use tokio::io::{AsyncBufReadExt, BufReader};

const TONE_HZ: f64 = 880.0;
/// The test tone's peak: 0.3 of full scale, about -10.5 dBFS (-13.5 dBFS as a level).
const TONE_PEAK: f64 = 0.3;

// ---- what the person at the console sees, with a copy in a log file --------------------------------
// Started without a command the program writes everything it shows to voiceroom-log.txt beside
// itself, so a tester can hand that file back instead of retyping the screen. Passwords never go there.

static LOG: OnceLock<Mutex<std::fs::File>> = OnceLock::new();
static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();

fn log_line(s: &str) {
    if let Some(f) = LOG.get() {
        if let Ok(mut f) = f.lock() {
            let _ = writeln!(f, "{s}");
        }
    }
}

/// A line for the person at the console (the error stream), kept in the log file when there is one.
macro_rules! say {
    ($($a:tt)*) => {{
        let s = format!($($a)*);
        eprintln!("{s}");
        crate::log_line(&s);
    }};
}

/// A line of result (standard output), kept in the log file when there is one.
macro_rules! out {
    ($($a:tt)*) => {{
        let s = format!($($a)*);
        println!("{s}");
        crate::log_line(&s);
    }};
}

/// "2026-11-23 14:05 UTC" from seconds since 1970, without a date library (days to date after Howard Hinnant).
fn utc(secs: i64) -> String {
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02} UTC", rem / 3600, rem % 3600 / 60)
}

fn open_log() {
    let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)) else { return };
    let path = dir.join("voiceroom-log.txt");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        let _ = writeln!(f, "\n==== Voice Room prototype {} · {} ====", env!("CARGO_PKG_VERSION"), utc(now));
        let _ = LOG.set(Mutex::new(f));
        let _ = LOG_PATH.set(path);
    }
}

/// The engine's own warnings and errors: to the console as before, and into the log file.
struct Tee;

impl Write for Tee {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let _ = std::io::stderr().write_all(buf);
        if let Some(f) = LOG.get() {
            if let Ok(mut f) = f.lock() {
                let _ = f.write_all(buf);
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

type ConsoleLines = tokio::io::Lines<BufReader<tokio::io::Stdin>>;
static CONSOLE: OnceLock<tokio::sync::Mutex<ConsoleLines>> = OnceLock::new();

/// One reader for everything typed at the console: the guided test's questions and the keys while joined.
fn console() -> &'static tokio::sync::Mutex<ConsoleLines> {
    CONSOLE.get_or_init(|| tokio::sync::Mutex::new(BufReader::new(tokio::io::stdin()).lines()))
}

/// The next line typed, without its line end; empty when there is no console (a test run).
async fn read_line_raw() -> String {
    console().lock().await.next_line().await.ok().flatten().unwrap_or_default()
}

async fn ask(prompt: &str) -> String {
    eprint!("{prompt}");
    let _ = std::io::stderr().flush();
    let answer = read_line_raw().await.trim().to_string();
    log_line(&format!("{prompt}{answer}"));
    answer
}

/// A password: not shown while typed where the console allows it, and never written to the log.
async fn ask_secret(prompt: &str) -> String {
    log_line(&format!("{prompt}(not logged)"));
    let p = prompt.to_string();
    match tokio::task::spawn_blocking(move || rpassword::prompt_password(p)).await {
        Ok(Ok(s)) => s,
        _ => {
            // no real console (a test run with piped input): read it as a plain line
            eprint!("{prompt}");
            let _ = std::io::stderr().flush();
            read_line_raw().await
        }
    }
}

async fn pause() {
    eprintln!();
    eprint!("Press Enter to close this window. ");
    let _ = std::io::stderr().flush();
    let _ = read_line_raw().await;
}

/// What a double click starts: the two checks that need no network, then questions for a room to join.
/// Nothing joins unless a room number is typed.
async fn guided_test() -> Result<()> {
    out!("Voice Room: native client prototype {} for testing. No browser engine inside.", env!("CARGO_PKG_VERSION"));
    if let Some(p) = LOG_PATH.get() {
        out!("What is shown here is also written to {}", p.display());
    }
    out!("");
    out!("1. Sound devices");
    if let Err(e) = devices() {
        say!("   {e:#}");
    }
    out!("");
    out!("2. Key check");
    if let Err(e) = selftest() {
        say!("   {e:#}");
    }
    out!("");
    out!("3. Join a room");
    out!("   This puts the prototype into a LIVE room as a normal guest. Nothing joins unless you pick a room.");
    const SITE: &str = "https://voice.entrosana.com";
    let typed = ask(&format!("   Site (Enter = {SITE}): ")).await;
    let site = if typed.is_empty() { SITE.to_string() } else { typed };
    let (list, _) = api::Site::new(&site)?.rooms(None).await?;
    for (i, r) in list.iter().enumerate() {
        out!("   {}  {}{}{}", i + 1, r.name, if r.pw { "   (password)" } else { "" }, if r.e2ee { "   (end-to-end encrypted)" } else { "" });
    }
    let pick = ask("   Room number (Enter alone = stop here and join nothing): ").await;
    if pick.is_empty() {
        out!("   Stopped. Nothing was joined.");
        return Ok(());
    }
    let n: usize = pick.parse().map_err(|_| anyhow!("\"{pick}\" is not a room number"))?;
    let room = list.get(n.wrapping_sub(1)).ok_or_else(|| anyhow!("there is no room number {n}"))?.clone();
    let name = ask("   Your name in the room: ").await;
    if name.is_empty() {
        out!("   No name given. Nothing was joined.");
        return Ok(());
    }
    let mut o = Opts::start();
    if room.pw || room.e2ee {
        o.password = ask_secret("   Password of this room (not shown while you type): ").await;
    }
    let mic = ask("   Microphone: number from the list above, Enter = the system's default, t = a test tone instead, n = none (listen only): ").await;
    let speaker = ask("   Loudspeaker: number from the list above, Enter = the system's default: ").await;
    match mic.as_str() {
        "" => {}
        "t" => o.mic = Mic::Tone(TONE_HZ, TONE_PEAK),
        "n" => o.mic = Mic::None,
        d => o.mic_device = Some(d.to_string()),
    }
    if !speaker.is_empty() {
        o.speaker_device = Some(speaker);
    }
    o.site = site;
    o.name = name;
    o.room = room.id.clone();
    o.play = true;
    out!("");
    out!("   Joining \"{}\". While in the room: m + Enter mutes or unmutes, q + Enter leaves.", room.name);
    join(&o).await?;
    out!("   Left the room.");
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Mic {
    Platform,
    /// pitch in Hz, peak (1: full scale)
    Tone(f64, f64),
    None,
}

struct Opts {
    site: String,
    name: String,
    password: String,
    room: String,
    mic: Mic,
    mic_device: Option<String>,
    /// --mic file:WAV: the recording sent in place of a microphone.
    mic_file: Option<Arc<Vec<i16>>>,
    speaker_device: Option<String>,
    aec: bool,
    ns: bool,
    agc: bool,
    bitrate: u64,
    seconds: Option<u64>,
    json: bool,
    /// Test aids for the bench: join with the right proof but a wrong key, or with no encryption at all,
    /// to show that what this client sends cannot be heard without the key.
    test_wrong_key: bool,
    test_no_e2ee: bool,
    /// Test aid: write what arrives from each person to DIR/<name>.s16 (48 kHz, mono, 16-bit), to look at it closely.
    record: Option<String>,
    /// Use the loudspeakers even when no microphone is sent (test tone or listen only).
    play: bool,
    /// Tell the site "I am in", as the page and the app do: the others' join notifications go out.
    /// Off unless asked for: a test join should not ring on anyone's phone.
    announce: bool,
}

/// name of the person -> what was heard from them
type Meters = Arc<Mutex<HashMap<String, (String, meter::Meter)>>>;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // No command = a double click on Windows: the guided test, with a log file, and the window stays open.
    let guided = args.is_empty();
    let mut logger = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn"));
    if guided {
        open_log();
        logger.target(env_logger::Target::Pipe(Box::new(Tee)));
    }
    logger.init();
    let result = if guided { guided_test().await } else { run(&args).await };
    let code = match result {
        Ok(()) => 0,
        Err(e) => {
            say!("error: {e:#}");
            1
        }
    };
    if guided {
        pause().await;
    }
    // not a plain return: the console reader's thread would keep the program alive
    std::process::exit(code);
}

async fn run(args: &[String]) -> Result<()> {
    let Some(cmd) = args.first() else {
        say!("usage: voiceroom selftest | devices | rooms --site URL | join --site URL --name NAME [...]");
        bail!("no command given");
    };
    let o = parse(&args[1..])?;
    match cmd.as_str() {
        "selftest" => selftest(),
        "devices" => devices().map(|_| ()),
        "rooms" => rooms(&o).await,
        "join" => {
            let report = join(&o).await?;
            if o.json {
                println!("{report}");
            }
            Ok(())
        }
        other => bail!("unknown command {other}"),
    }
}

fn on_off(v: &str) -> Result<bool> {
    match v {
        "on" | "true" | "1" => Ok(true),
        "off" | "false" | "0" => Ok(false),
        _ => bail!("expected on or off, got {v}"),
    }
}

impl Opts {
    fn start() -> Opts {
        Opts {
            site: String::new(),
            name: String::new(),
            password: String::new(),
            room: String::new(),
            mic: Mic::Platform,
            mic_device: None,
            mic_file: None,
            speaker_device: None,
            aec: true,
            ns: true,
            agc: true,
            bitrate: 48_000,
            seconds: None,
            json: false,
            test_wrong_key: false,
            test_no_e2ee: false,
            record: None,
            play: false,
            announce: false,
        }
    }
}

fn parse(args: &[String]) -> Result<Opts> {
    let mut o = Opts::start();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = || it.next().cloned().ok_or_else(|| anyhow!("{a} needs a value"));
        match a.as_str() {
            "--site" => o.site = val()?,
            "--name" => o.name = val()?,
            "--password" => o.password = val()?,
            "--room" => o.room = val()?,
            "--mic" => {
                let v = val()?;
                o.mic = match v.as_str() {
                    "platform" => Mic::Platform,
                    "none" => Mic::None,
                    "tone" => Mic::Tone(TONE_HZ, TONE_PEAK),
                    t if t.starts_with("tone:") => {
                        let mut parts = t[5..].splitn(2, ':');
                        let hz = parts.next().unwrap_or("").parse().context("tone:HZ needs a number")?;
                        let peak = match parts.next() {
                            Some(dbfs) => {
                                let dbfs: f64 = dbfs.parse().context("tone:HZ:DBFS needs a number of dBFS")?;
                                if !(-60.0..=0.0).contains(&dbfs) {
                                    bail!("tone:HZ:DBFS takes -60 to 0 dBFS");
                                }
                                10f64.powf(dbfs / 20.0)
                            }
                            None => TONE_PEAK,
                        };
                        Mic::Tone(hz, peak)
                    }
                    f if f.starts_with("file:") => {
                        o.mic_file = Some(recording(&f[5..])?);
                        Mic::Tone(0.0, TONE_PEAK)
                    }
                    _ => bail!("--mic is platform, tone, tone:HZ, tone:HZ:DBFS, file:WAV or none"),
                }
            }
            "--mic-device" => o.mic_device = Some(val()?),
            "--speaker-device" => o.speaker_device = Some(val()?),
            "--aec" => o.aec = on_off(&val()?)?,
            "--ns" => o.ns = on_off(&val()?)?,
            "--agc" => o.agc = on_off(&val()?)?,
            "--bitrate" => o.bitrate = val()?.parse().context("--bitrate needs a number")?,
            "--seconds" => o.seconds = Some(val()?.parse().context("--seconds needs a number")?),
            "--json" => o.json = true,
            "--test-wrong-key" => o.test_wrong_key = true,
            "--test-no-e2ee" => o.test_no_e2ee = true,
            "--record" => o.record = Some(val()?),
            "--play" => o.play = true,
            "--announce" => o.announce = true,
            other => bail!("unknown option {other}"),
        }
    }
    Ok(o)
}

fn selftest() -> Result<()> {
    let mut ok = true;
    for (pw, salt, iter, auth, key) in keys::VECTORS {
        let t = Instant::now();
        let k = keys::derive(pw, salt, iter);
        let good = k.auth == auth && k.key == key && keys::acceptable(salt, iter);
        ok &= good;
        out!("key derivation, {iter} rounds: {} in {} ms", if good { "OK" } else { "MISMATCH" }, t.elapsed().as_millis());
    }
    if !ok {
        bail!("the key derivation does not match the server's vectors");
    }
    Ok(())
}

fn platform() -> Result<PlatformAudio> {
    PlatformAudio::new().map_err(|e| anyhow!("no usable sound devices ({e:?})"))
}

/// Lists the sound devices; returns how many microphones and loudspeakers there are.
fn devices() -> Result<(usize, usize)> {
    let audio = platform()?;
    let mics: Vec<_> = audio.recording_devices().collect();
    let speakers: Vec<_> = audio.playout_devices().collect();
    out!("Microphones:");
    for d in &mics {
        out!("  [{}] {}   id: {}", d.index, d.name, d.id.as_str());
    }
    if mics.is_empty() {
        out!("  (none found)");
    }
    out!("Loudspeakers:");
    for d in &speakers {
        out!("  [{}] {}   id: {}", d.index, d.name, d.id.as_str());
    }
    if speakers.is_empty() {
        out!("  (none found)");
    }
    out!(
        "Processing in use: echo cancellation {:?}, gain control {:?}, noise suppression {:?}",
        audio.active_aec_type(),
        audio.active_agc_type(),
        audio.active_ns_type()
    );
    Ok((mics.len(), speakers.len()))
}

/// A device by its number in the list, its id, or a part of its name.
fn choose<T: Clone>(what: &str, want: &str, list: &[(usize, String, String, T)]) -> Result<T> {
    if let Ok(i) = want.parse::<usize>() {
        return list.iter().find(|d| d.0 == i).map(|d| d.3.clone()).ok_or_else(|| anyhow!("no {what} number {i}"));
    }
    if let Some(d) = list.iter().find(|d| d.2 == want) {
        return Ok(d.3.clone());
    }
    let low = want.to_lowercase();
    let hits: Vec<_> = list.iter().filter(|d| d.1.to_lowercase().contains(&low)).collect();
    match hits.len() {
        1 => Ok(hits[0].3.clone()),
        0 => bail!("no {what} matches \"{want}\""),
        _ => bail!("several {what}s match \"{want}\""),
    }
}

fn setup_platform(o: &Opts) -> Result<PlatformAudio> {
    let audio = platform()?;
    // Without this the engine joins anyway and sends silence.
    if o.mic == Mic::Platform && audio.recording_devices().next().is_none() {
        bail!("no microphone found (Windows: Settings > System > Sound). To listen only: --mic none, or n in the guided test");
    }
    if audio.playout_devices().next().is_none() {
        say!("warning: no loudspeaker or headphones found: you will not hear the others");
    }
    if let (Mic::Platform, Some(want)) = (o.mic, &o.mic_device) {
        let list: Vec<_> = audio.recording_devices().map(|d| (d.index, d.name.clone(), d.id.as_str().to_string(), d.id)).collect();
        let id = choose("microphone", want, &list)?;
        audio.set_recording_device(&id).map_err(|e| anyhow!("could not select the microphone ({e:?})"))?;
        say!("microphone: {}", list.iter().find(|d| d.3 == id).map(|d| d.1.as_str()).unwrap_or("?"));
    }
    if let Some(want) = &o.speaker_device {
        let list: Vec<_> = audio.playout_devices().map(|d| (d.index, d.name.clone(), d.id.as_str().to_string(), d.id)).collect();
        let id = choose("loudspeaker", want, &list)?;
        audio.set_playout_device(&id).map_err(|e| anyhow!("could not select the loudspeaker ({e:?})"))?;
        say!("loudspeaker: {}", list.iter().find(|d| d.3 == id).map(|d| d.1.as_str()).unwrap_or("?"));
    }
    let mut ap = AudioProcessingOptions::default();
    ap.echo_cancellation = o.aec;
    ap.noise_suppression = o.ns;
    ap.auto_gain_control = o.agc;
    audio.configure_audio_processing(ap).map_err(|e| anyhow!("could not set the audio processing ({e:?})"))?;
    Ok(audio)
}

async fn rooms(o: &Opts) -> Result<()> {
    if o.site.is_empty() {
        bail!("rooms needs --site");
    }
    let (list, _) = api::Site::new(&o.site)?.rooms(None).await?;
    for r in list {
        out!(
            "{:<14} {:<24} {}{}{}",
            r.id,
            r.name,
            r.kind,
            if r.pw { ", own password" } else { "" },
            if r.e2ee { ", end-to-end encrypted" } else { "" }
        );
    }
    Ok(())
}

fn pick_room(list: &[api::RoomInfo], want: &str, resolved: Option<&str>) -> Result<api::RoomInfo> {
    if want.is_empty() {
        return list.iter().find(|r| r.id == "main").cloned().ok_or_else(|| anyhow!("the site lists no main room"));
    }
    let low = want.to_lowercase();
    list.iter()
        .find(|r| r.id == want)
        .or_else(|| resolved.and_then(|id| list.iter().find(|r| r.id == id)))
        .or_else(|| list.iter().find(|r| r.name.to_lowercase() == low))
        .cloned()
        .ok_or_else(|| anyhow!("no room \"{want}\" (an unlisted room needs its link's part after #)"))
}

/// The samples of a recording to send in place of a microphone (--mic file:WAV): 48 kHz, one channel,
/// 16 bit, as the bench's speech recordings are.
fn recording(path: &str) -> Result<Arc<Vec<i16>>> {
    let b = std::fs::read(path).with_context(|| format!("could not read {path}"))?;
    let le16 = |at: usize| u16::from_le_bytes([b[at], b[at + 1]]);
    let le32 = |at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    if b.len() < 44 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        bail!("{path} is not a WAV file");
    }
    let (mut at, mut fits, mut samples) = (12, false, Vec::new());
    while at + 8 <= b.len() {
        let size = le32(at + 4) as usize;
        let body = at + 8;
        if &b[at..at + 4] == b"fmt " && body + 16 <= b.len() {
            // PCM, one channel, 48 kHz, 16 bit
            fits = le16(body) == 1 && le16(body + 2) == 1 && le32(body + 4) == 48_000 && le16(body + 14) == 16;
        } else if &b[at..at + 4] == b"data" {
            let end = (body + size).min(b.len());
            samples = b[body..end].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
        }
        at = body + size + (size & 1);
    }
    if !fits || samples.len() < 480 {
        bail!("{path} must be a 48 kHz, one-channel, 16-bit WAV recording");
    }
    Ok(Arc::new(samples))
}

/// A steady test tone in place of a microphone, its peak at `peak` (1: full scale), or a recording played
/// round and round, 10 ms at a time. The source's queue paces it.
fn tone(source: NativeAudioSource, hz: f64, peak: f64, file: Option<Arc<Vec<i16>>>, stop: Arc<AtomicBool>) {
    tokio::spawn(async move {
        let mut n: u64 = 0;
        while !stop.load(Ordering::Relaxed) {
            let mut frame = AudioFrame::new(48_000, 1, 480);
            for (i, s) in frame.data.to_mut().iter_mut().enumerate() {
                if let Some(f) = &file {
                    *s = f[((n + i as u64) % f.len() as u64) as usize];
                    continue;
                }
                let t = (n + i as u64) as f64 / 48_000.0;
                *s = (peak * (2.0 * std::f64::consts::PI * hz * t).sin() * 32767.0) as i16;
            }
            n += 480;
            if source.capture_frame(&frame).await.is_err() {
                break;
            }
        }
    });
}

/// Measure what arrives from one person (after decryption and decoding).
fn listen(track: RemoteAudioTrack, identity: String, name: String, meters: Meters, record: Option<String>) {
    tokio::spawn(async move {
        let mut file = record.and_then(|dir| {
            let safe: String = name.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
            std::fs::File::create(std::path::Path::new(&dir).join(format!("{safe}.s16"))).ok().map(std::io::BufWriter::new)
        });
        let mut stream = NativeAudioStream::new(track.rtc_track(), 48_000, 1);
        while let Some(frame) = stream.next().await {
            if let Some(f) = file.as_mut() {
                let bytes: Vec<u8> = frame.data.iter().flat_map(|s| s.to_le_bytes()).collect();
                let _ = f.write_all(&bytes).and_then(|_| f.flush());
            }
            let mut m = meters.lock().unwrap();
            let e = m.entry(identity.clone()).or_insert_with(|| (name.clone(), meter::Meter::default()));
            e.1.push(&frame.data, frame.sample_rate, frame.num_channels);
        }
    });
}

fn r1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

async fn join(o: &Opts) -> Result<Value> {
    if o.site.is_empty() || o.name.is_empty() {
        bail!("join needs --site and --name");
    }
    let site = api::Site::new(&o.site)?;
    let (list, resolved) = site.rooms(Some(o.room.as_str())).await?;
    let room_info = pick_room(&list, &o.room, resolved.as_deref())?;

    // The sound devices come before the join: with them, WebRTC plays the others through the loudspeaker
    // itself, and a missing microphone stops here, before the site has counted a join.
    let audio = if o.mic == Mic::Platform {
        Some(setup_platform(o)?)
    } else if o.play {
        // no microphone is sent, so a sound system that cannot be used only costs the listening
        match setup_platform(o) {
            Ok(a) => Some(a),
            Err(e) => {
                say!("warning: {e:#}: you will not hear the others");
                None
            }
        }
    } else {
        None
    };

    let prep = engine::prepare(&site, &room_info, &api::Who::Guest(o.name.clone()), &o.password, &engine::new_device()?).await?;
    if let Some(ms) = prep.key_ms {
        say!("key derived on this device in {ms} ms ({} rounds)", prep.rounds);
    }
    let (j, key, derive_ms) = (prep.join, prep.key, prep.key_ms);

    let mut ro = RoomOptions::default();
    if j.e2ee && !o.test_no_e2ee {
        let mut key = key.ok_or_else(|| anyhow!("the room is encrypted but there is no key"))?;
        if o.test_wrong_key {
            key.push('x');
        }
        ro.encryption = Some(engine::e2ee(key));
    }

    let (room, mut events) = Room::connect(&j.url, &j.token, ro).await.context("could not connect to the media server")?;
    if o.announce && !j.grant.is_empty() {
        match site.announce(&j.grant).await {
            Ok(status) => say!("told the site this join is in the room (answer {status})"),
            Err(e) => say!("could not tell the site this join is in the room: {e:#}"),
        }
    }
    let me = room.local_participant();
    say!(
        "joined \"{}\" as {}{}",
        j.room_name,
        j.name,
        if j.e2ee { " (end-to-end encrypted)" } else { "" }
    );
    for p in room.remote_participants().values() {
        say!("  here: {}", p.name());
    }
    if let Some(a) = &audio {
        say!(
            "sound processing: echo cancellation {:?}, gain control {:?}, noise suppression {:?}",
            a.active_aec_type(),
            a.active_agc_type(),
            a.active_ns_type()
        );
    }

    let stop = Arc::new(AtomicBool::new(false));
    let track = match o.mic {
        Mic::Platform => Some(LocalAudioTrack::create_audio_track("microphone", audio.as_ref().unwrap().rtc_source())),
        Mic::Tone(hz, peak) => {
            let source = NativeAudioSource::new(AudioSourceOptions::default(), 48_000, 1, 200);
            tone(source.clone(), hz, peak, o.mic_file.clone(), stop.clone());
            Some(LocalAudioTrack::create_audio_track("microphone", RtcAudioSource::Native(source)))
        }
        Mic::None => None,
    };
    if let Some(t) = &track {
        let po = engine::publish_options(j.dtx, j.red, j.e2ee, o.bitrate);
        let floor = engine::loss_floor(j.red, j.e2ee);
        if floor > 0 {
            say!("lost packets: Opus carries a second copy of each packet in the next (told to expect at least {floor} % lost)");
        }
        me.publish_track(LocalTrack::Audio(t.clone()), po).await.context("could not publish the microphone")?;
        say!("microphone on ({})", match o.mic {
            Mic::Platform => "sound device".to_string(),
            Mic::Tone(..) if o.mic_file.is_some() => "a recording".to_string(),
            Mic::Tone(hz, peak) => format!("test tone {hz} Hz, peak {:.1} dBFS", 20.0 * peak.log10()),
            Mic::None => String::new(),
        });
    }

    let meters: Meters = Arc::new(Mutex::new(HashMap::new()));
    let mut log: Vec<Value> = Vec::new();
    let mut left: Option<String> = None;
    let started = Instant::now();
    let end = tokio::time::Instant::now() + Duration::from_secs(o.seconds.unwrap_or(0));
    let mut lines = console().lock().await;
    let mut typing = true;
    loop {
        tokio::select! {
            ev = events.recv() => {
                let Some(ev) = ev else { break };
                let t = r1(started.elapsed().as_secs_f64());
                match ev {
                    RoomEvent::ParticipantConnected(p) => {
                        say!("  joined: {}", p.name());
                        log.push(json!({ "t": t, "event": "joined", "who": p.name() }));
                    }
                    RoomEvent::ParticipantDisconnected(p) => {
                        say!("  left: {}", p.name());
                        log.push(json!({ "t": t, "event": "left", "who": p.name() }));
                    }
                    RoomEvent::TrackSubscribed { track: RemoteTrack::Audio(a), participant, .. } => {
                        log.push(json!({ "t": t, "event": "hearing", "who": participant.name() }));
                        listen(a, participant.identity().to_string(), participant.name(), meters.clone(), o.record.clone());
                    }
                    RoomEvent::TrackMuted { participant, .. } => say!("  muted: {}", participant.name()),
                    RoomEvent::TrackUnmuted { participant, .. } => say!("  unmuted: {}", participant.name()),
                    RoomEvent::E2eeStateChanged { participant, state } => {
                        say!("  encryption, {}: {:?}", participant.name(), state);
                        log.push(json!({ "t": t, "event": "e2ee", "who": participant.name(), "state": format!("{state:?}") }));
                    }
                    RoomEvent::ParticipantEncryptionStatusChanged { participant, is_encrypted } => {
                        log.push(json!({ "t": t, "event": "encrypted", "who": participant.name(), "is": is_encrypted }));
                    }
                    RoomEvent::ActiveSpeakersChanged { speakers } if !o.json => {
                        let names: Vec<String> = speakers.iter().map(|p| p.name()).collect();
                        if !names.is_empty() {
                            say!("  speaking: {}", names.join(", "));
                        }
                    }
                    RoomEvent::Reconnecting => say!("  connection lost, reconnecting"),
                    RoomEvent::Reconnected => say!("  reconnected"),
                    RoomEvent::Disconnected { reason } => {
                        left = Some(format!("{reason:?}"));
                        break;
                    }
                    _ => {}
                }
            }
            _ = tokio::time::sleep_until(end), if o.seconds.is_some() => break,
            _ = tokio::signal::ctrl_c() => break,
            line = lines.next_line(), if typing => match line {
                Ok(Some(l)) => match l.trim() {
                    "q" => break,
                    "m" => if let Some(t) = &track {
                        if t.is_muted() { t.unmute(); say!("microphone on"); } else { t.mute(); say!("microphone muted"); }
                    },
                    _ => {}
                },
                _ => typing = false, // no console (a test run): carry on without it
            },
        }
    }

    // what went out, as WebRTC counts it
    let (mut bytes, mut packets, mut header_bytes) = (0u64, 0u64, 0u64);
    // the codec the media server's answer settled on, with its fmtp line (usedtx=1 is DTX)
    let mut codec = String::new();
    if let Some(t) = &track {
        if let Ok(stats) = t.get_stats().await {
            let (mut codecs, mut used) = (HashMap::new(), Vec::new());
            for s in stats {
                match s {
                    RtcStats::OutboundRtp(out) => {
                        bytes += out.sent.bytes_sent;
                        packets += out.sent.packets_sent;
                        header_bytes += out.outbound.header_bytes_sent;
                        used.push(out.stream.codec_id);
                    }
                    RtcStats::Codec(c) => {
                        codecs.insert(c.rtc.id, format!("{} {}", c.codec.mime_type, c.codec.sdp_fmtp_line));
                    }
                    _ => {}
                }
            }
            codec = used.iter().filter_map(|id| codecs.get(id).cloned()).collect::<Vec<_>>().join(", ");
        }
    }
    stop.store(true, Ordering::Relaxed);
    let _ = room.close().await;
    drop(audio);

    let mut heard = Map::new();
    for (name, m) in meters.lock().unwrap().values() {
        let d = m.dominant();
        heard.insert(
            name.clone(),
            json!({
                "seconds": r1(m.seconds()),
                "level_dbfs": m.rms_dbfs().map(r1),
                "tone_hz": d.map(|x| x.0),
                "tone_share": d.map(|x| (x.1 * 100.0).round() / 100.0),
                "blocks": m.blocks,
                "clear_tone_blocks": m.clear_tones(),
                "first_clear_block": m.first_clear,
                "first_tone_block": m.first_tones(),
            }),
        );
        if !o.json {
            out!(
                "heard {name}: {:.1} s, {} dBFS{}",
                m.seconds(),
                m.rms_dbfs().map(|x| format!("{x:.1}")).unwrap_or_else(|| "n/a".into()),
                d.map(|x| format!(", strongest test tone {} Hz ({:.0} % of the sound)", x.0, x.1 * 100.0)).unwrap_or_default()
            );
        }
    }
    Ok(json!({
        "joined": true,
        "room": j.room_name,
        "room_id": j.room_id,
        "identity": j.identity,
        "e2ee": j.e2ee,
        "red": j.red && !j.e2ee,
        "dtx": j.dtx,
        "key_ms": derive_ms.map(|x| x as u64),
        "seconds": r1(started.elapsed().as_secs_f64()),
        "sent": { "bytes": bytes, "packets": packets, "header_bytes": header_bytes, "codec": codec },
        // what the microphone's Opus encoder was last told to expect lost, in percent (null: left to WebRTC)
        "expected_loss": engine::expected_loss(),
        "heard": heard,
        "left": left,
        "log": log,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(utc(0), "1970-01-01 00:00 UTC");
        assert_eq!(utc(951_782_400), "2000-02-29 00:00 UTC");
        assert_eq!(utc(1_700_000_000), "2023-11-14 22:13 UTC");
    }
}
