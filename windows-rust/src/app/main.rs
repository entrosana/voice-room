//! Voice Room, native: the app with its own window. No browser engine: the window is drawn by egui,
//! the sound and the connection are LiveKit's Rust SDK with WebRTC compiled in.
//! The console tool for tests is the other program of this package (voiceroom-cli, src/main.rs).
//!
//! For tests (bench screenshots), through the environment:
//!   VOICEROOM_SITE=http://localhost:8790   another site than the live one
//!   VOICEROOM_DATA=dir                     where settings and the log go
//!   VOICEROOM_TEST_TONE=1                  a test tone instead of the microphone, no sound device touched
//!   VOICEROOM_LOGIN="Name|password"       log in by itself (an individual login, or the owner)
//!   VOICEROOM_AUTOJOIN="Room|Name|password"  join by itself
//!   VOICEROOM_OPEN=rooms|options|mic|login|account|private|menu|contacts|call   which fold-out or card is open
//!   VOICEROOM_EVENTS=url                   the join stream to listen to (the live site's is built in)
//!   VOICEROOM_AUTOANSWER=1                 a call that rings is answered by itself (CALLS.md)
//!   VOICEROOM_AUTOCALL="Name|Name"         in a room, these contacts are called by themselves
//!   VOICEROOM_NO_TRAY=1                    no icon in the notification area
//!   VOICEROOM_MULTI=1                      a second copy may run beside the first
//!   VOICEROOM_FAKE_MICS="Name one|Name two"  made-up microphones for a picture (with the test tone)
//!   VOICEROOM_FAKE_OUTS="Name one|Name two"  made-up loudspeakers, the same way
//!   VOICEROOM_TEST_NO_MIC=1                the first so many tries find no microphone (with the test tone)
//!   VOICEROOM_LIGHT=1|0                    the page's lighter or darker look, whatever the system says
//!   VOICEROOM_RING_TEST=1                  draws only five rings with fixed bars (compared with test/calib.html)
//!   VOICEROOM_GROUND_TEST=1                draws only the ground (compared with a browser's by test/ground.sh)
//!   VOICEROOM_SCALE=2                      everything drawn that many times larger (a high-resolution screen)
//!   VOICEROOM_PLAYOUT_LOG=1                logs once a second how loud the sound is that would be played,
//!                                          its peak, and what the limiter took off
//!   VOICEROOM_HEIGHT=3900                  the window that tall (a long page in one picture)
//!   VOICEROOM_LEVELS_LOG=file              every ring update the window draws as "unix ms, name, average level,
//!                                          number of the look" (test/reactrun.sh, test/compare.py)
//!   VOICEROOM_FRAME_LOG=1                  logs once a second how many frames were drawn, how long they took,
//!                                          and how many of them showed a new look at the rings
//!   VOICEROOM_BOXES=file                   with VOICEROOM_SHOT: where the window puts its parts (test/layout.sh)
//!   VOICEROOM_BOXES_EVERY=1                with VOICEROOM_BOXES: written after every frame, so a test can click by them
//!   VOICEROOM_SENT_LOG=1                   logs once a second the bitrate the microphone really went out at
//!   VOICEROOM_WHISTLE_LOG=1                logs every whistle that begins (test/whistlerun.sh)
//!   VOICEROOM_TEST_BUNCH=n                 the rings get the microphone's sound n pieces at a time, as from a
//!                                          computer that does not hand it over every 10 ms
//!   VOICEROOM_TEST_LINK="8:poor,14:good"   this many seconds after the join, act as if the media server had
//!                                          rated this connection so (the mic quality's step down)
//!   VOICEROOM_LOSS_FLOOR=n                 the Opus encoder is told to expect at least n % of its packets lost,
//!                                          in every room (0: never); normally 10 in an encrypted room on a
//!                                          media server reached over UDP, else 0 (engine.rs `loss_floor`)
//!   VOICEROOM_SHOT=file.png VOICEROOM_SHOT_AT=seconds   save a picture of the window, then quit
#![cfg_attr(windows, windows_subsystem = "windows")]

// shared with the console tool, which uses some parts this program does not
#[allow(dead_code)]
#[path = "../api.rs"]
mod api;
mod audio;
#[allow(dead_code)]
#[path = "../engine.rs"]
mod engine;
mod ground;
#[allow(dead_code)]
#[path = "../keys.rs"]
mod keys;
mod levels;
mod limiter;
mod mic_keys;
mod session;
mod settings;
mod shadow;
mod sound;
mod theme;
mod tray;
mod ui;
mod update;
mod watch;
mod widgets;

use std::{io::Write, path::PathBuf, sync::Mutex};

use eframe::egui;

const BITRATES: [u64; 3] = [24_000, 48_000, 96_000];

/// The log: the app has no console, so what it has to say goes into a file (and to the error stream).
struct LogFile(Mutex<Option<std::fs::File>>);

impl Write for &LogFile {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let _ = std::io::stderr().write_all(buf);
        if let Ok(mut f) = self.0.lock() {
            if let Some(f) = f.as_mut() {
                let _ = f.write_all(buf);
                let _ = f.flush();
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

static LOG: LogFile = LogFile(Mutex::new(None));
static LOG_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Beside the program when that folder can be written (so a tester can hand it back), else in the app's folder.
fn start_log() {
    let name = "voiceroom-native-log.txt";
    let beside = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join(name)));
    let own = settings::data_dir().map(|d| {
        let _ = std::fs::create_dir_all(&d);
        d.join(name)
    });
    for path in [beside, own].into_iter().flatten() {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(f, "\n==== Voice Room native {} ====", ui::VERSION);
            *LOG.0.lock().unwrap() = Some(f);
            *LOG_PATH.lock().unwrap() = Some(path);
            break;
        }
    }
    let _ = env_logger::Builder::new()
        .format(|buf, record| {
            let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            let day = s % 86400.0;
            writeln!(buf, "{:02}:{:02}:{:06.3} [{}] {}", (day / 3600.0) as u32, ((day % 3600.0) / 60.0) as u32, day % 60.0, record.level(), record.args())
        })
        .filter_level(log::LevelFilter::Warn)
        .filter_module("voiceroom", log::LevelFilter::Info)
        // the sound engine's own warnings stay out: one of them repeats twelve times a second once
        // someone has left a room (seen with the Windows build), and a tester's log must stay readable.
        // Its errors stay in. RUST_LOG=libwebrtc=warn brings the warnings back.
        .filter_module("libwebrtc", log::LevelFilter::Error)
        .parse_default_env()
        .target(env_logger::Target::Pipe(Box::new(&LOG)))
        .try_init();
}

/// Something went so wrong that there is no window to say it in.
fn tell(text: &str) {
    log::error!("{text}");
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn MessageBoxW(hwnd: *mut core::ffi::c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
        }
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let log = LOG_PATH.lock().ok().and_then(|p| p.clone()).map(|p| format!("\n\nDetails: {}", p.display())).unwrap_or_default();
        let (t, c) = (wide(&format!("{text}{log}")), wide("Voice Room native"));
        unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), 0x10) };
    }
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

const LIVE_SITE: &str = "https://voice.entrosana.com";
/// The live site's join stream (wss-front.mjs /events): each join the moment it is announced.
const LIVE_EVENTS: &str = "https://voice.entrosana.com:50443/events";

fn main() {
    // "Start with Windows" starts the app with --tray: straight into the notification area
    let start_hidden = std::env::args().skip(1).any(|a| a == "--tray");
    // after an update (update.rs): the version this one replaces ends first, so its single-app mark is gone
    let updated = update::updated_from();
    if let Some(pid) = updated {
        update::wait_for(pid);
    }
    // one app: a second start brings the first one's window up (not at login) and ends
    if env("VOICEROOM_MULTI").is_none() && tray::already_running(!start_hidden) {
        return;
    }
    start_log();
    if let Some(pid) = updated {
        log::info!("update: started as {} after process {pid} ended", ui::VERSION);
    }
    if let Some(gone) = update::remove_leftover() {
        log::info!("update: the old version's file {}", if gone { "is removed" } else { "is still held by Windows; it goes at a later start" });
    }
    std::panic::set_hook(Box::new(|info| tell(&format!("Voice Room native stopped unexpectedly.\n{info}"))));
    let settings = settings::Settings::load();
    let pair = |v: String| {
        let mut it = v.splitn(2, '|').map(str::to_string);
        Some((it.next()?, it.next().unwrap_or_default()))
    };
    let hooks = ui::Hooks {
        shot: env("VOICEROOM_SHOT").map(PathBuf::from),
        shot_at: env("VOICEROOM_SHOT_AT").and_then(|v| v.parse().ok()).unwrap_or(4.0),
        auto_login: env("VOICEROOM_LOGIN").and_then(pair),
        auto_join: env("VOICEROOM_AUTOJOIN").and_then(|v| {
            let mut it = v.splitn(3, '|').map(str::to_string);
            Some((it.next()?, it.next()?, it.next().unwrap_or_default()))
        }),
        open: env("VOICEROOM_OPEN").unwrap_or_default(),
        light: env("VOICEROOM_LIGHT").map(|v| v == "1"),
        start_hidden,
        ring_test: env("VOICEROOM_RING_TEST").is_some(),
        ground_test: env("VOICEROOM_GROUND_TEST").is_some(),
        auto_answer: env("VOICEROOM_AUTOANSWER").as_deref() == Some("1"),
        auto_call: env("VOICEROOM_AUTOCALL").map(|v| v.split('|').map(str::to_string).filter(|n| !n.is_empty()).collect()).unwrap_or_default(),
        auto_update: env("VOICEROOM_AUTOUPDATE").as_deref() == Some("1"),
    };
    let site = env("VOICEROOM_SITE").unwrap_or_else(|| LIVE_SITE.to_string());
    let tray = tray::Tray::start(env("VOICEROOM_NO_TRAY").is_none());
    let cfg = session::Config {
        events_url: env("VOICEROOM_EVENTS").or_else(|| (site == LIVE_SITE).then(|| LIVE_EVENTS.to_string())),
        site: site.clone(),
        device: settings.device.clone(),
        test_tone: env("VOICEROOM_TEST_TONE").as_deref() == Some("1"),
        fake_mics: env("VOICEROOM_FAKE_MICS").map(|v| v.split('|').map(str::to_string).collect()).unwrap_or_default(),
        fake_outs: env("VOICEROOM_FAKE_OUTS").map(|v| v.split('|').map(str::to_string).collect()).unwrap_or_default(),
        test_no_mic: env("VOICEROOM_TEST_NO_MIC").and_then(|v| v.parse().ok()).unwrap_or(0),
        mic: settings.mic.clone(),
        out: settings.out.clone(),
        noise_suppression: session::Ns::from_index(settings.ns),
        volume: settings.volume,
        bitrate: BITRATES[settings.quality.min(2)],
        data_dir: settings::data_dir(),
        tray: tray.clone(),
        // the update's version file and EXE (the bench: VOICEROOM_UPDATE_BASE, a server of its own)
        update_base: env("VOICEROOM_UPDATE_BASE").unwrap_or_else(|| format!("{site}/download/")),
    };
    log::info!("start: site {}, renderer OpenGL{}", cfg.site, if start_hidden { ", into the notification area" } else { "" });

    // test aid: the window that many times larger, as on a high-resolution screen
    let scale = env("VOICEROOM_SCALE").and_then(|v| v.parse::<f32>().ok()).filter(|v| (0.5..=4.0).contains(v)).unwrap_or(1.0);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(format!("Voice Room {} (native rust build)", ui::VERSION))
        .with_inner_size([470.0 * scale, 880.0 * scale])
        .with_min_inner_size([360.0, 560.0]);
    if let Some(h) = env("VOICEROOM_HEIGHT").and_then(|v| v.parse::<f32>().ok()) {
        viewport = viewport.with_inner_size([470.0 * scale, h * scale]); // test aid: a long page in one picture
    }
    if env("VOICEROOM_RING_TEST").is_some() {
        // test aid: only five rings with fixed bars, the size of test/calib.html's page
        viewport = viewport.with_inner_size([416.0 * scale, 80.0 * scale]).with_min_inner_size([100.0, 60.0]);
    }
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/icons/app-256.png")) {
        viewport = viewport.with_icon(icon);
    }
    // No dithering: the renderer would add its noise to every layer it paints, and where the ground's five
    // layers lie on each other that adds up to more than a step of 255 either way. The page's own grain
    // already hides any banding, and without it the colours are the page's to the step.
    let options = eframe::NativeOptions { viewport, centered: true, dithering: false, ..Default::default() };
    let exit_tray = tray.clone();
    let result = eframe::run_native(
        "voiceroom-native",
        options,
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            cc.egui_ctx.set_fonts(theme::fonts());
            theme::apply(&cc.egui_ctx);
            if let Some(scale) = env("VOICEROOM_SCALE").and_then(|v| v.parse::<f32>().ok()) {
                cc.egui_ctx.set_pixels_per_point(scale); // test aid: an enlarged window, as on a high-resolution screen
            }
            // the window as Windows knows it: the icon's menu brings it back, closing it hides it
            #[cfg(windows)]
            {
                use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                if let Ok(RawWindowHandle::Win32(w)) = cc.window_handle().map(|h| h.as_raw()) {
                    tray.set_window(w.hwnd.get());
                }
            }
            let handle = session::spawn(cfg, cc.egui_ctx.clone());
            tray.connect(handle.tx.clone(), handle.state.clone(), handle.watch.clone());
            Ok(Box::new(ui::App::new(handle, tray, settings, site, hooks)))
        }),
    );
    exit_tray.remove();
    if let Err(e) = result {
        tell(&format!("The window could not be opened: {e}"));
        std::process::exit(1);
    }
    // not a plain return: the room's thread may still be closing
    std::process::exit(0);
}
