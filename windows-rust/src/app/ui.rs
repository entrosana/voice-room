//! The window: the current Voice Room's page, rebuilt (site/index.php, site/style.css, site/app.js),
//! plus the mark that tells this app from the current one: "native rust build", small, beside the title.
use std::{collections::HashMap, sync::OnceLock, time::Instant};

use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, CursorIcon, Key, Pos2, Rect, Sense, Shadow, Stroke, StrokeKind, Ui, Vec2};

use crate::{
    api::RoomInfo,
    audio,
    session::{Cmd, Handle, Nav, Ns, Phase, State, FFT},
    settings::Settings,
    theme::{self, alpha, mix, Pal, Sz},
    tray::Tray,
    widgets::{self, icons, Badge, Ctl, Hue, LogoLive, Row, RowClick, HALF},
};

mod birds;
mod dash;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Saver / Standard / High, as the page's QUALITY table.
const BITRATES: [u64; 3] = [24_000, 48_000, 96_000];

// the page's own texts (site/app.js, object T) for what the window itself checks or says
const BAD_NAME: &str = "Please enter a name (32 characters max).";
const PW_SHORT: &str = "Please enter a password.";
const PW_MISMATCH: &str = "The two passwords don't match.";
const NEED_CURRENT: &str = "Enter your current password to save changes.";
const NOTHING_CHANGED: &str = "Nothing changed.";
const BAD_ROOM_NAME: &str = "The name must be 1 to 32 characters.";
const PRIV_ASK_OPEN: &str = "Without a password, anyone with the link can join your room and listen, and it is not end-to-end encrypted. Make it open?";
const PRIV_ASK_DELETE: &str = "Delete your private room? Everyone in it is disconnected.";
const PRIV_ABOUT: &str = "With a password, only people who have it can hear your room, the owner included: the password never leaves your device, and the audio is end-to-end encrypted. Without one, your room is open: anyone with its link can join, and it is not encrypted. Send the link (and the password) to whoever you want in it.";
const PRIV_NOTE: &str = "Private room, end-to-end encrypted: its password never leaves this device.";
const OPEN_PRIV_NOTE: &str = "Open room: no password needed. Not end-to-end encrypted.";
const ENC_NOTE: &str = "End-to-end encrypted: its password never leaves this device.";
const OPEN_NOTE: &str = "Open room: no password needed.";
const MAIL: &str = "info@entrosana.com";

/// Test aids, set through the environment (bench screenshots): see main.rs.
#[derive(Default)]
pub struct Hooks {
    pub shot: Option<std::path::PathBuf>,
    pub shot_at: f64,
    pub auto_login: Option<(String, String)>,
    pub auto_join: Option<(String, String, String)>,
    pub open: String,
    pub light: Option<bool>,
    /// "Start with Windows": straight into the notification area.
    pub start_hidden: bool,
    /// Draw only five rings with fixed bars: the same patterns as test/calib.html draws with the web
    /// app's own canvas code, to lay the two pictures on top of each other.
    pub ring_test: bool,
}

/// Outside the room one card shows at a time.
#[derive(Clone, Copy, PartialEq)]
enum Card {
    Join,
    Login,
    Setup,
    Account,
    Private,
    /// The owner dashboard.
    Owner,
}

/// What a browser would ask in a dialog; here the question stands in the card.
#[derive(Clone, Copy, PartialEq)]
enum Confirm {
    Open,
    Delete,
}

/// One person's ring: the page's meter (an analyser's smoothed bins, and the 20 bar levels made of them).
#[derive(Clone)]
struct Meter {
    smooth: [f32; 41],
    lvl: [f32; HALF],
    avg: f32,
}

impl Default for Meter {
    fn default() -> Self {
        Meter { smooth: [0.0; 41], lvl: [0.0; HALF], avg: 0.0 }
    }
}

impl Meter {
    fn settle(&mut self) {
        self.avg = self.lvl.iter().sum::<f32>() / HALF as f32;
    }

    /// Someone else's ring, from the sound that arrives from them: what the page's AnalyserNode does
    /// (fftSize 256, Blackman window, smoothing 0.7, -100 to -30 dB as 0 to 255), then the page's bars:
    /// the speech band, log-spaced, fast attack, slow decay.
    fn hear(&mut self, x: &[f32; FFT]) {
        let (window, turn) = tables();
        for (k, turn) in turn.iter().enumerate().skip(1) {
            let (mut re, mut im) = (0.0f32, 0.0f32);
            for n in 0..FFT {
                let v = x[n] * window[n];
                re += v * turn[n].0;
                im -= v * turn[n].1;
            }
            let mag = (re * re + im * im).sqrt() / FFT as f32;
            self.smooth[k] = 0.7 * self.smooth[k] + 0.3 * mag;
        }
        for k in 0..HALF {
            let bin = 1 + ((k as f32 / (HALF as f32 - 1.0)).powf(1.7) * 39.0).round() as usize;
            let db = 20.0 * self.smooth[bin].max(1e-10).log10();
            let byte = (255.0 / 70.0 * (db + 100.0)).floor().clamp(0.0, 255.0);
            let v = ((byte / 255.0 - 0.2) / 0.8).max(0.0);
            self.lvl[k] = v.max(self.lvl[k] * 0.84);
        }
        self.settle();
    }

    /// Your own ring. The sound engine captures the microphone itself and hands the app only how loud
    /// it is, not the samples: so the bars follow that loudness (in dB, on the page's scale), in a
    /// voice's usual shape, lows stronger than highs, kept alive by a slow wobble.
    fn own(&mut self, level: f32, t: f32) {
        let g = ((20.0 * level.max(1e-6).log10() + 50.0) / 40.0).clamp(0.0, 1.0);
        for k in 0..HALF {
            let tilt = 1.0 - 0.55 * (k as f32 / (HALF as f32 - 1.0));
            let wobble = 0.72 + 0.28 * (0.5 + 0.5 * (t * (5.0 + 0.37 * k as f32) + 1.9 * k as f32).sin());
            self.lvl[k] = (g * tilt * wobble).max(self.lvl[k] * 0.84);
        }
        self.settle();
    }

    fn fade(&mut self) {
        for l in &mut self.lvl {
            *l *= 0.84;
        }
        self.settle();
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

pub struct App {
    session: Handle,
    tray: Tray,
    settings: Settings,
    site: String,
    // the join card
    name: String,
    password: String,
    room_id: String,
    // which card shows outside the room, and its account menu
    card: Card,
    focus: bool,
    menu_open: bool,
    /// What the window itself has to say in the open card (a field left empty, two passwords that
    /// differ); else the room thread's message shows.
    local_msg: Option<(String, bool)>,
    // the individual login
    login_name: String,
    login_pw: String,
    remember: bool,
    // choosing a password with a personal link
    setup_key: String,
    setup_hi: String,
    setup_user: String,
    setup_pw: String,
    setup_pw2: String,
    // name and password
    acc_name: String,
    acc_pw: String,
    acc_new: String,
    acc_new2: String,
    // your private room
    priv_name: String,
    priv_pw: String,
    priv_pw2: String,
    priv_listed: bool,
    priv_rev: u32,
    confirm: Option<Confirm>,
    /// "Remove <name> from the room?": identity and name.
    kick_ask: Option<(String, String)>,
    /// The owner dashboard's forms.
    dash: dash::Form,
    /// Whistle birds, and where each person's avatar is in the window (they start there).
    birds: birds::Birds,
    avatars: HashMap<String, Pos2>,
    // the rings and the header ring
    meters: HashMap<String, Meter>,
    logo: LogoLive,
    levels_at: f64,
    copied: Option<Instant>,
    started: Instant,
    hooks: Hooks,
    shot_asked: bool,
    auto_logged: bool,
    auto_joined: bool,
    opened: bool,
    sized: bool,
    name_missing: bool,
    frames: u64,
    quitting: bool,
    /// The window's area, for the birds' flight.
    window: Rect,
    /// The page's fine grain, tiled over the ground.
    grain: Option<egui::TextureHandle>,
}

impl App {
    pub fn new(session: Handle, tray: Tray, settings: Settings, site: String, hooks: Hooks) -> Self {
        App {
            name: settings.name.clone(),
            room_id: settings.room.clone(),
            password: String::new(),
            session,
            tray,
            settings,
            site,
            card: Card::Join,
            focus: false,
            menu_open: false,
            local_msg: None,
            login_name: String::new(),
            login_pw: String::new(),
            remember: true,
            setup_key: String::new(),
            setup_hi: String::new(),
            setup_user: String::new(),
            setup_pw: String::new(),
            setup_pw2: String::new(),
            acc_name: String::new(),
            acc_pw: String::new(),
            acc_new: String::new(),
            acc_new2: String::new(),
            priv_name: String::new(),
            priv_pw: String::new(),
            priv_pw2: String::new(),
            priv_listed: false,
            priv_rev: 0,
            confirm: None,
            kick_ask: None,
            dash: dash::Form::default(),
            birds: birds::Birds::default(),
            avatars: HashMap::new(),
            meters: HashMap::new(),
            logo: LogoLive::default(),
            levels_at: 0.0,
            copied: None,
            started: Instant::now(),
            hooks,
            shot_asked: false,
            auto_logged: false,
            auto_joined: false,
            opened: false,
            sized: false,
            name_missing: false,
            frames: 0,
            quitting: false,
            window: Rect::NOTHING,
            grain: None,
        }
    }

    fn send(&self, cmd: Cmd) {
        let _ = self.session.tx.send(cmd);
    }

    fn room<'a>(&self, st: &'a State) -> Option<&'a RoomInfo> {
        st.rooms.iter().find(|r| r.id == self.room_id).or_else(|| st.rooms.first())
    }

    fn join(&mut self, st: &State) {
        let Some(room) = self.room(st).cloned() else { return };
        let logged = st.login.is_some();
        let name = self.name.trim().to_string();
        self.name_missing = !logged && name.is_empty();
        if self.name_missing || st.phase != Phase::Idle {
            return;
        }
        if !logged {
            self.settings.name = name.clone();
        }
        self.settings.room = room.id.clone();
        self.settings.save();
        let password = std::mem::take(&mut self.password);
        self.send(Cmd::Join { room, name, password });
    }

    /// Turns to another card (the account pill, a card's "Cancel").
    fn open(&mut self, card: Card) {
        self.card = card;
        self.menu_open = false;
        self.local_msg = None;
        self.confirm = None;
        self.focus = true;
        self.send(Cmd::ClearCardMsg);
    }

    /// The room thread asks for another card: after a login or logout, a personal link that was checked.
    fn go(&mut self, nav: Nav) {
        self.menu_open = false;
        self.local_msg = None;
        self.confirm = None;
        self.focus = true;
        for pw in [&mut self.login_pw, &mut self.setup_pw, &mut self.setup_pw2, &mut self.acc_pw, &mut self.acc_new, &mut self.acc_new2] {
            pw.clear();
        }
        match nav {
            Nav::Join => self.card = Card::Join,
            Nav::Login { name, note } => {
                self.card = Card::Login;
                self.login_name = name;
                self.local_msg = (!note.is_empty()).then_some((note, false));
            }
            Nav::Setup { key, name } => {
                self.card = Card::Setup;
                self.setup_key = key;
                self.setup_hi = name.clone();
                self.setup_user = name;
            }
        }
    }

    /// The open card's message: the window's own if it has one, else the room thread's.
    fn card_msg(&self, st: &State) -> (String, bool) {
        self.local_msg.clone().unwrap_or((st.card_msg.clone(), st.card_err))
    }

    fn say(&mut self, text: &str, err: bool) {
        self.local_msg = Some((text.to_string(), err));
    }

    /// The rings' levels, about 30 times a second as in the page: everyone's own bars, and for the
    /// header ring the loudest unmuted voice per band.
    fn levels(&mut self, st: &State, now: f64) {
        if now - self.levels_at < 0.030 {
            return;
        }
        self.levels_at = now;
        let own = self.session.sound.own_level.lock().map(|l| *l).unwrap_or(0.0);
        if let Ok(heard) = self.session.sound.heard.lock() {
            for person in &st.people {
                let m = self.meters.entry(person.identity.clone()).or_default();
                if person.muted {
                    *m = Meter::default();
                } else if person.me {
                    // your own microphone as it is sent; only its loudness where the engine hands over no samples
                    match audio::own::<FFT>() {
                        Some(x) => m.hear(&x),
                        None => m.own(own, now as f32),
                    }
                } else {
                    match heard.get(&person.identity).filter(|t| t.fresh()) {
                        Some(tail) => m.hear(&tail.newest::<FFT>()),
                        None => m.fade(),
                    }
                }
            }
        }
        self.meters.retain(|id, _| st.people.iter().any(|x| &x.identity == id));
        // whistles: a finer look at the same sound, in step with the rings
        let window = self.window;
        if let Ok(heard) = self.session.sound.heard.lock() {
            for person in &st.people {
                let lvl = self.meters.get(&person.identity).map(|m| m.lvl).unwrap_or([0.0; HALF]);
                let own;
                let sound = if person.me {
                    own = audio::own_with_time::<{ birds::LOOK }>();
                    own.as_ref().map(|(x, at)| (x, *at))
                } else {
                    own = heard.get(&person.identity).filter(|t| t.fresh()).map(|t| (t.newest::<{ birds::LOOK }>(), t.last));
                    own.as_ref().map(|(x, at)| (x, *at))
                };
                self.birds.listen(&person.identity, sound, &lvl, person.muted, self.avatars.get(&person.identity).copied(), window, now);
            }
        }
        let mut room = [0.0f32; HALF];
        for person in st.people.iter().filter(|x| !x.muted) {
            if let Some(m) = self.meters.get(&person.identity) {
                for (r, l) in room.iter_mut().zip(m.lvl.iter()) {
                    *r = r.max(*l);
                }
            }
        }
        let avg = room.iter().sum::<f32>() / HALF as f32;
        levels_log(st, &self.meters);
        self.logo = LogoLive { lvl: room, avg, spin: (self.logo.spin + avg * 0.8) % 360.0 }; // ~15 degrees a second at a normal speaking level
    }

    /// Closing the window keeps Voice Room running in the notification area, as the current app:
    /// after leaving the room, so nobody stays in a room unseen.
    fn closing(&mut self, ctx: &egui::Context) {
        if self.hooks.start_hidden && self.frames == 2 && self.tray.keeps_running() {
            self.tray.hide();
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting && self.tray.keeps_running() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.send(Cmd::Leave);
            self.tray.hide();
            log::info!("window closed: the app stays in the notification area");
            if !self.settings.hinted {
                self.settings.hinted = true;
                self.settings.save();
                self.tray.hint();
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.frames += 1;
        frame_log(frame.info().cpu_usage);
        // the page's lighter look where the system asks for light, its darker one otherwise
        let light = self.hooks.light.unwrap_or(ctx.system_theme() == Some(egui::Theme::Light));
        let p = theme::pal(light);
        let nav = self.session.state.lock().ok().and_then(|mut s| s.nav.take());
        let st = self.session.state.lock().map(|s| s.clone()).unwrap_or_default();
        if self.hooks.ring_test {
            egui::CentralPanel::default().frame(egui::Frame::new().fill(p.surface2)).show(ctx, |ui| {
                let patterns: [[f32; HALF]; 5] = [
                    std::array::from_fn(|k| (1.0 - k as f32 / 14.0).max(0.0)),
                    [0.5; HALF],
                    [0.04; HALF],
                    [1.0; HALF],
                    std::array::from_fn(|k| (1.0 - (k as f32 - 5.0).abs() / 3.0).max(0.0)),
                ];
                for (i, lvl) in patterns.iter().enumerate() {
                    let avg = lvl.iter().sum::<f32>() / HALF as f32;
                    widgets::ring(ui, &p, pos2(8.0 + i as f32 * 80.0 + 32.0, 8.0 + 32.0), Some(lvl), avg, false);
                }
            });
            self.test_aids(ctx, &st);
            return;
        }
        if let Some(nav) = nav {
            self.go(nav);
        }
        if st.my_room_rev != self.priv_rev {
            // the private room was read or changed: its name into the field, the passwords out of theirs
            self.priv_rev = st.my_room_rev;
            self.priv_name = st.my_room.as_ref().map(|r| r.label.clone()).unwrap_or_default();
            self.priv_pw.clear();
            self.priv_pw2.clear();
            self.confirm = None;
        }
        if st.login.is_none() && matches!(self.card, Card::Account | Card::Private | Card::Owner) {
            self.card = Card::Join;
        }
        self.closing(ctx);

        // never taller than the screen (the current app: 94 % of the work area)
        if !self.sized && (std::env::var_os("VOICEROOM_SCALE").is_some() || std::env::var_os("VOICEROOM_HEIGHT").is_some()) {
            self.sized = true; // an enlarged test window keeps its size
        }
        if !self.sized {
            if let Some(m) = ctx.input(|i| i.viewport().monitor_size) {
                self.sized = true;
                let h = (m.y * 0.94 - 40.0).min(880.0);
                if h < 880.0 && h > 400.0 {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(470.0, h)));
                }
            }
        }

        let in_room = matches!(st.phase, Phase::Connected | Phase::Reconnecting);
        if in_room {
            self.levels(&st, ctx.input(|i| i.time));
        } else if !self.meters.is_empty() || self.kick_ask.is_some() {
            self.meters.clear();
            self.logo = LogoLive::default();
            self.kick_ask = None;
            self.birds.clear();
            self.avatars.clear();
        }
        self.window = ctx.screen_rect();

        egui::CentralPanel::default().frame(egui::Frame::new().fill(p.bg)).show(ctx, |ui| {
            let full = ui.max_rect();
            background(ui, &p, full);
            let grain = self.grain.get_or_insert_with(|| grain_texture(ctx));
            let mut mesh = egui::Mesh::with_texture(grain.id());
            let uv = full.size() * ctx.pixels_per_point() / 160.0;
            mesh.add_rect_with_uv(full, Rect::from_min_max(pos2(0.0, 0.0), pos2(uv.x, uv.y)), Color32::WHITE);
            ui.painter().add(egui::Shape::mesh(mesh));
            let s = theme::sz(full.width());
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let in_room = matches!(st.phase, Phase::Connected | Phase::Reconnecting);
                let wide = !in_room && self.card == Card::Owner; // the dashboard: .shell.wide
                let w = (full.width().min(if wide { 640.0 } else { 460.0 }) - 32.0).max(200.0);
                let side = ((full.width() - w) / 2.0).max(0.0);
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    ui.add_space(side);
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        // .topbar: log in and out only outside the room
                        if in_room {
                            ui.add_space(16.0);
                        } else {
                            self.topbar(ui, &p, &s, &st);
                        }
                        let live = self.logo;
                        if !in_room && self.card == Card::Owner {
                            self.owner_header(ui, &p, &s, &st);
                        } else {
                            self.header(ui, &p, &s, in_room.then_some(&live));
                        }
                        if in_room {
                            self.room_card(ui, &p, &s, &st);
                        } else {
                            match self.card {
                                Card::Owner => self.owner_view(ui, &p, &s, &st),
                                Card::Join => self.join_card(ui, &p, &s, &st),
                                Card::Login => self.login_card(ui, &p, &s, &st),
                                Card::Setup => self.setup_card(ui, &p, &s, &st),
                                Card::Account => self.account_card(ui, &p, &s, &st),
                                Card::Private => self.private_card(ui, &p, &s, &st),
                            }
                        }
                        // "Tell me when someone joins": under the join card and under the room
                        if in_room || self.card == Card::Join {
                            self.notify_card(ui, &p, &s, &st);
                        }
                        credit(ui, &p);
                    });
                });
                ui.add_space(28.0);
            });
        });

        if self.birds.draw(ctx, &p, ctx.input(|i| i.time)) {
            ctx.request_repaint(); // birds in the air: every frame
        } else if in_room {
            ctx.request_repaint_after(std::time::Duration::from_millis(33)); // the rings and the header ring move
        }
        self.test_aids(ctx, &st);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.settings.save();
        self.tray.remove();
        // closing the window in a room: leave properly, so the others see it at once
        self.send(Cmd::Leave);
        let t = Instant::now();
        while t.elapsed().as_millis() < 1500 {
            if self.session.state.lock().map(|s| s.phase == Phase::Idle).unwrap_or(true) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    }
}

/// Test aid (VOICEROOM_FRAME_LOG=1): once a second, how many frames were drawn and how long they took.
fn frame_log(cpu: Option<f32>) {
    static ON: OnceLock<bool> = OnceLock::new();
    static STATE: std::sync::Mutex<(Option<Instant>, u32, f32, f32)> = std::sync::Mutex::new((None, 0, 0.0, 0.0));
    if !*ON.get_or_init(|| std::env::var_os("VOICEROOM_FRAME_LOG").is_some()) {
        return;
    }
    let Ok(mut s) = STATE.lock() else { return };
    let start = *s.0.get_or_insert_with(Instant::now);
    s.1 += 1;
    let c = cpu.unwrap_or(0.0) * 1000.0;
    s.2 += c;
    s.3 = s.3.max(c);
    if start.elapsed().as_secs_f32() >= 1.0 {
        log::info!("frames: {} a second, each {:.1} ms of work on average, at most {:.1} ms", s.1, s.2 / s.1 as f32, s.3);
        *s = (Some(Instant::now()), 0, 0.0, 0.0);
    }
}

/// Test aid (VOICEROOM_LEVELS_LOG=file): every ring update as "unix ms, name, average level", to compare the
/// rings' movement over time with the web app's (test/reactivity.js).
fn levels_log(st: &State, meters: &HashMap<String, Meter>) {
    use std::io::Write as _;
    static FILE: OnceLock<Option<std::sync::Mutex<std::fs::File>>> = OnceLock::new();
    let file = FILE.get_or_init(|| {
        let path = std::env::var_os("VOICEROOM_LEVELS_LOG")?;
        std::fs::OpenOptions::new().create(true).append(true).open(path).ok().map(std::sync::Mutex::new)
    });
    let Some(file) = file else { return };
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let mut out = String::new();
    for person in &st.people {
        if let Some(m) = meters.get(&person.identity) {
            out.push_str(&format!("{ms}\t{}\t{:.4}\n", person.name, m.avg));
        }
    }
    if let Ok(mut f) = file.lock() {
        let _ = f.write_all(out.as_bytes());
    }
}

fn h2(ui: &mut Ui, p: &Pal, text: &str) {
    widgets::text(ui, theme::line(ui, text, theme::sans(18.4), p.ink, -0.09));
    ui.add_space(10.0);
}

/// .occ: a quiet explanation.
fn occ(ui: &mut Ui, p: &Pal, s: &Sz, text: &str) {
    widgets::text(ui, theme::para(ui, text, theme::sans(s.small), p.muted, 0.0, ui.available_width(), 1.6));
    ui.add_space(16.0);
}

/// .msg: what a form answers, quiet or as a warning.
fn msg(ui: &mut Ui, p: &Pal, s: &Sz, text: &str, err: bool) {
    if text.is_empty() {
        return;
    }
    ui.add_space(12.0);
    widgets::text(ui, theme::para(ui, text, theme::sans(s.small), if err { p.warn } else { p.muted }, 0.0, ui.available_width(), 1.6));
}

fn enter(r: &egui::Response, ui: &Ui) -> bool {
    r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

/// A personal link pasted where a name belongs: its key (...#k= and 20 to 64 letters, digits, - or _).
fn personal_key(text: &str) -> Option<String> {
    let at = text.find("#k=")? + 3;
    let key: String = text[at..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').take(64).collect();
    (key.len() >= 20).then_some(key)
}

/// What kind of room this is, under the picker (the page's roomNote).
fn room_note(r: &RoomInfo) -> &'static str {
    if r.kind == "private" {
        if r.e2ee {
            PRIV_NOTE
        } else {
            OPEN_PRIV_NOTE
        }
    } else if r.e2ee {
        ENC_NOTE
    } else if r.kind == "owner" && !r.own {
        OPEN_NOTE
    } else {
        ""
    }
}

impl App {
    /// .topbar: the account corner. Logged out, the pill offers the other way in; logged in, it is your
    /// name and opens the menu.
    fn topbar(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, st: &State) {
        let logged = st.login.is_some();
        let owner = st.login.as_ref().map(|l| l.owner).unwrap_or(false);
        if self.card == Card::Owner {
            // the page's "Back to the room" pill
            if widgets::account_pill(ui, p, s, "Back to the room", false, ui.ctx().screen_rect().width() * 0.6).clicked() {
                self.open(Card::Join);
            }
            return;
        }
        let label = match &st.login {
            Some(l) if !l.name.is_empty() => l.name.clone(),
            Some(_) => "Logged in".to_string(),
            None if self.card == Card::Join => "Individual login".to_string(),
            None => "General login".to_string(),
        };
        let resp = widgets::account_pill(ui, p, s, &label, logged, ui.ctx().screen_rect().width() * 0.46);
        if resp.clicked() {
            if logged {
                self.menu_open = !self.menu_open;
            } else if self.card == Card::Join {
                self.open(Card::Login);
            } else {
                self.open(Card::Join);
            }
        }
        if logged && (self.menu_open || self.hooks.open == "menu") {
            // the owner's name and password live on the owner page; an individual login has its own room
            let items: Vec<(&str, u8, bool)> = if owner {
                vec![("Owner dashboard", 0, false), ("Log out", 3, true)]
            } else {
                vec![("Your private room", 1, false), ("Name and password", 2, false), ("Log out", 3, true)]
            };
            let width = items.iter().map(|i| theme::line(ui, i.0, theme::mono(s.small), p.ink2, 0.0).size().x + 1.6 * s.small).fold(128.0_f32, f32::max);
            let mut pick = None;
            let shown = egui::Area::new(egui::Id::new("acct-menu"))
                .order(egui::Order::Foreground)
                .pivot(egui::Align2::RIGHT_TOP)
                .fixed_pos(resp.rect.right_bottom() + vec2(0.0, 6.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(p.surface)
                        .stroke(Stroke::new(1.0_f32, p.line))
                        .corner_radius(8)
                        .inner_margin(egui::Margin::same(6))
                        .shadow(Shadow { offset: [0, 4], blur: 12, spread: 0, color: Color32::from_black_alpha(77) })
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = Vec2::ZERO;
                            ui.set_width(width);
                            for (label, id, warn) in &items {
                                if widgets::menu_item(ui, p, s, label, *warn).clicked() {
                                    pick = Some(*id);
                                }
                            }
                        });
                });
            let outside = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().map(|at| !shown.response.rect.contains(at) && !resp.rect.contains(at)).unwrap_or(false));
            if outside || pick.is_some() {
                self.menu_open = false;
            }
            match pick {
                Some(0) => {
                    self.open(Card::Owner);
                    self.dash = dash::Form::default();
                    self.send(Cmd::DashLoad);
                }
                Some(1) => {
                    self.open(Card::Private);
                    self.priv_pw.clear();
                    self.priv_pw2.clear();
                    self.send(Cmd::PrivLoad);
                }
                Some(2) => {
                    self.open(Card::Account);
                    self.acc_name = st.login.as_ref().map(|l| l.name.clone()).unwrap_or_default();
                    for pw in [&mut self.acc_pw, &mut self.acc_new, &mut self.acc_new2] {
                        pw.clear();
                    }
                }
                Some(3) => {
                    // back to the public front door, whatever card was open
                    self.card = Card::Join;
                    self.send(Cmd::Logout);
                }
                _ => {}
            }
        } else if !logged {
            self.menu_open = false;
        }
    }

    /// The dashboard's head: "Owner · <name>" over the title, without the room mark (as the page).
    fn owner_header(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, st: &State) {
        ui.add_space(4.0);
        let name = st.login.as_ref().map(|l| l.name.clone()).unwrap_or_default();
        let eyebrow = if name.is_empty() { "OWNER".to_string() } else { format!("OWNER · {}", name.to_uppercase()) };
        let sub = theme::line(ui, &eyebrow, theme::mono(s.small), p.seal, 0.2 * s.small);
        let title = theme::line(ui, "Voice Room", theme::sans(30.4), p.ink, -0.304);
        let block = s.small * 1.3 + 4.0 + 30.4 * 1.04;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), block), Sense::hover());
        ui.painter().galley(pos2(rect.min.x, rect.min.y + (s.small * 1.3 - sub.size().y) / 2.0), sub, p.seal);
        let ty = rect.min.y + s.small * 1.3 + 4.0 + (30.4 * 1.04 - title.size().y) / 2.0;
        let after = rect.min.x + title.size().x;
        let mid = ty + title.size().y / 2.0;
        ui.painter().galley(pos2(rect.min.x, ty), title, p.ink);
        let tag = theme::line(ui, "native rust build", theme::mono(s.small), p.muted, 0.04 * s.small);
        ui.painter().galley(pos2(after + 12.0, mid + 30.4 * 0.36 - tag.size().y), tag, p.muted);
        ui.add_space(24.0);
    }

    /// .brand: the room mark, the eyebrow, the title, and this app's own mark.
    fn header(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, live: Option<&LogoLive>) {
        ui.add_space(4.0);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
        let logo = Rect::from_min_size(rect.min, vec2(58.0, 58.0));
        ui.painter().add(Shadow { offset: [0, 0], blur: 14, spread: 0, color: alpha(p.seal, 0.16) }.as_shape(logo.shrink(12.0), CornerRadius::same(40)));
        // in the room the ring talks with whoever is talking; outside it is the drawn logo
        widgets::logo(ui, logo, p.seal, live);
        let sub = theme::line(ui, "PRIVATE · PASSWORD PROTECTED", theme::mono(s.small), p.seal, 0.2 * s.small);
        let title = theme::line(ui, "Voice Room", theme::sans(30.4), p.ink, -0.304);
        let x = rect.min.x + 58.0 + 16.0;
        let block = s.small * 1.3 + 4.0 + 30.4 * 1.04;
        let top = rect.center().y - block / 2.0;
        ui.painter().galley(pos2(x, top + (s.small * 1.3 - sub.size().y) / 2.0), sub, p.seal);
        let ty = top + s.small * 1.3 + 4.0 + (30.4 * 1.04 - title.size().y) / 2.0;
        let after = x + title.size().x;
        let mid = ty + title.size().y / 2.0;
        ui.painter().galley(pos2(x, ty), title, p.ink);
        // the mark that tells this app from the current one (owner, 2026-11-23: «native rust build», «more
        // subtle writing», no colour behind it): small quiet letters beside the title, on its baseline
        let tag = theme::line(ui, "native rust build", theme::mono(s.small), p.muted, 0.04 * s.small);
        ui.painter().galley(pos2(after + 12.0, mid + 30.4 * 0.36 - tag.size().y), tag, p.muted);
        ui.add_space(24.0);
    }

    /// #join: the general login, or, logged in, the individual one ("Joining as <name>").
    fn join_card(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, st: &State) {
        let mut go = false;
        let logged = st.login.clone();
        widgets::card(ui, p, s, |ui| {
            h2(ui, p, if logged.is_some() { "Individual login" } else { "General login" });
            if let Some(l) = &logged {
                let name = if l.name.is_empty() { "yourself" } else { l.name.as_str() };
                let parts = [("Joining as ", theme::sans(s.body), p.ink2, false), (name, theme::sans_bold(s.body), p.ink, false)];
                widgets::text(ui, theme::rich(ui, &parts, ui.available_width(), 1.6));
                ui.add_space(16.0);
            }
            if st.rooms.len() > 1 {
                widgets::text(ui, theme::line(ui, "Room", theme::sans(s.small), p.ink2, 0.0));
                ui.add_space(5.6);
                self.room_select(ui, p, s, st);
                if let Some(note) = self.room(st).map(room_note).filter(|n| !n.is_empty()) {
                    ui.add_space(8.0);
                    widgets::text(ui, theme::para(ui, note, theme::sans(s.small), p.muted, 0.0, ui.available_width(), 1.6));
                }
                if let Some(link) = self.room(st).map(|r| r.link.clone()).filter(|l| !l.is_empty()) {
                    ui.add_space(8.8);
                    self.copy_link(ui, p, s, &link);
                }
                ui.add_space(17.6);
            }
            if logged.is_none() {
                let name = widgets::field(ui, p, s, "Your name", &mut self.name, false, 32);
                go |= enter(&name, ui);
            }
            // a guest: not for an open room; logged in: only where the room asks
            if self.room(st).map(|r| r.pw || r.e2ee).unwrap_or(logged.is_none()) {
                let pw = widgets::field(ui, p, s, "Room password", &mut self.password, true, 4096);
                go |= enter(&pw, ui);
            }
            go |= widgets::primary(ui, p, Some(icons::mic()), "Join", st.phase == Phase::Idle).clicked();
            let (text, err) = if st.phase == Phase::Joining {
                ("Connecting…".to_string(), false)
            } else if self.name_missing {
                (BAD_NAME.to_string(), true)
            } else {
                (st.join_msg.clone(), st.join_err)
            };
            msg(ui, p, s, &text, err);
            // where the page says "Get the app: Android · Windows": which app this is
            ui.add_space(16.0);
            let g = theme::line(ui, &format!("native rust build {VERSION}"), theme::mono(s.small), p.muted, 0.04 * s.small);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y), Sense::hover());
            ui.painter().galley(pos2(rect.center().x - g.size().x / 2.0, rect.min.y), g, p.muted);
        });
        if go {
            self.join(st);
        }
    }

    /// #login: the individual login. A personal link pasted into the name goes on to "Choose your password".
    fn login_card(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, st: &State) {
        let (mut go, mut cancel) = (false, false);
        widgets::card(ui, p, s, |ui| {
            h2(ui, p, "Individual login");
            let name = widgets::field(ui, p, s, "Name", &mut self.login_name, false, 200);
            let pw = widgets::field(ui, p, s, "Password", &mut self.login_pw, true, 4096);
            if std::mem::take(&mut self.focus) {
                if self.login_name.is_empty() { &name } else { &pw }.request_focus();
            }
            go |= enter(&name, ui) | enter(&pw, ui);
            widgets::checkbox(ui, p, s, "Remember me on this device", &mut self.remember);
            go |= widgets::primary(ui, p, None, "Log in", !st.busy).clicked();
            let (text, err) = self.card_msg(st);
            msg(ui, p, s, &text, err);
            // .occ.first (in the page the link is opened; here it is pasted into the name)
            ui.add_space(14.0);
            let first = "First time with a personal link? Paste it into the name above to choose your password. Want an individual login, or forgot your password? Contact ";
            let f = theme::sans(s.small);
            let g = theme::rich(ui, &[(first, f.clone(), p.muted, false), (MAIL, f.clone(), p.ink2, true), (".", f, p.muted, false)], ui.available_width(), 1.6);
            let (rect, resp) = ui.allocate_exact_size(g.size(), Sense::click());
            ui.painter().galley(rect.min, g.clone(), p.muted);
            let on_mail = |at: Pos2| {
                let i = g.cursor_from_pos(at - rect.min).ccursor.index;
                let from = first.chars().count();
                (from..from + MAIL.chars().count()).contains(&i)
            };
            if resp.hover_pos().map(on_mail).unwrap_or(false) {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                if resp.clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(format!("mailto:{MAIL}")));
                }
            }
            cancel = widgets::link_block(ui, p, s, "Cancel", false).clicked();
        });
        if go {
            let user = self.login_name.trim().to_string();
            if let Some(key) = personal_key(&user) {
                self.local_msg = None;
                self.send(Cmd::OpenLink(key));
            } else if !user.is_empty() && !self.login_pw.is_empty() {
                self.local_msg = None;
                self.send(Cmd::Login { user, password: self.login_pw.clone(), remember: self.remember });
            }
        }
        if cancel {
            self.open(Card::Join);
        }
    }

    /// #setup: a personal link, opened for the first time: choose your password.
    fn setup_card(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, st: &State) {
        let (mut go, mut cancel) = (false, false);
        widgets::card(ui, p, s, |ui| {
            h2(ui, p, "Choose your password");
            let hi = if self.setup_hi.is_empty() { "there" } else { self.setup_hi.as_str() };
            let f = theme::sans(s.small);
            let parts = [
                ("Hi ", f.clone(), p.muted, false),
                (hi, theme::sans_bold(s.small), p.ink, false),
                (". With your name and this password you can log in on any device. It doesn't expire: it stays valid until the owner removes you.", f, p.muted, false),
            ];
            widgets::text(ui, theme::rich(ui, &parts, ui.available_width(), 1.6));
            ui.add_space(16.0);
            let a = widgets::field(ui, p, s, "Your name (you can change it)", &mut self.setup_user, false, 32);
            let b = widgets::field(ui, p, s, "Your password (any length, any characters)", &mut self.setup_pw, true, 4096);
            let c = widgets::field(ui, p, s, "The same password again", &mut self.setup_pw2, true, 4096);
            if std::mem::take(&mut self.focus) {
                b.request_focus();
            }
            go |= enter(&a, ui) | enter(&b, ui) | enter(&c, ui);
            widgets::checkbox(ui, p, s, "Remember me on this device", &mut self.remember);
            go |= widgets::primary(ui, p, None, "Save password", !st.busy).clicked();
            let (text, err) = self.card_msg(st);
            msg(ui, p, s, &text, err);
            cancel = widgets::link_block(ui, p, s, "Not now", false).clicked();
        });
        if go {
            let name = self.setup_user.trim().to_string();
            if name.is_empty() || name.chars().count() > 32 {
                self.say(BAD_NAME, true);
            } else if self.setup_pw.is_empty() {
                self.say(PW_SHORT, true);
            } else if self.setup_pw != self.setup_pw2 {
                self.say(PW_MISMATCH, true);
            } else {
                self.local_msg = None;
                self.send(Cmd::Setup { key: self.setup_key.clone(), name, password: self.setup_pw.clone(), remember: self.remember });
            }
        }
        if cancel {
            self.setup_key.clear();
            self.open(Card::Join);
        }
    }

    /// #account: logged in, change your own name and / or password (the current password confirms it).
    fn account_card(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, st: &State) {
        let (mut go, mut cancel) = (false, false);
        widgets::card(ui, p, s, |ui| {
            h2(ui, p, "Name and password");
            let a = widgets::field(ui, p, s, "Name", &mut self.acc_name, false, 32);
            let b = widgets::field(ui, p, s, "Current password", &mut self.acc_pw, true, 4096);
            let c = widgets::field(ui, p, s, "New password (leave empty to keep yours)", &mut self.acc_new, true, 4096);
            let d = widgets::field(ui, p, s, "The same new password again", &mut self.acc_new2, true, 4096);
            if std::mem::take(&mut self.focus) {
                b.request_focus();
            }
            go |= enter(&a, ui) | enter(&b, ui) | enter(&c, ui) | enter(&d, ui);
            occ(ui, p, s, "A new password logs you out on your other devices; log in there with the new one.");
            go |= widgets::primary(ui, p, None, "Save", !st.busy).clicked();
            let (text, err) = self.card_msg(st);
            msg(ui, p, s, &text, err);
            cancel = widgets::link_block(ui, p, s, "Cancel", false).clicked();
        });
        if go {
            let name = self.acc_name.trim().to_string();
            if name.is_empty() || name.chars().count() > 32 {
                self.say(BAD_NAME, true);
            } else if self.acc_pw.is_empty() {
                self.say(NEED_CURRENT, true);
            } else if self.acc_new != self.acc_new2 {
                self.say(PW_MISMATCH, true);
            } else {
                self.local_msg = None;
                self.send(Cmd::Account { current: self.acc_pw.clone(), name, new_password: self.acc_new.clone() });
            }
        }
        if cancel {
            self.open(Card::Join);
        }
    }

    /// #private: an individual login's own private room: make it, give it a password or open it, name it,
    /// list it or hide it, delete it.
    fn private_card(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, st: &State) {
        let room = st.my_room.clone();
        let mut todo: Option<Cmd> = None;
        let (mut save, mut back) = (false, false);
        widgets::card(ui, p, s, |ui| {
            h2(ui, p, "Your private room");
            occ(ui, p, s, PRIV_ABOUT);
            if let Some(r) = &room {
                let state = format!(
                    "{} {}",
                    if r.open { "Right now your room is open: no password, not encrypted." } else { "Right now your room has a password and is end-to-end encrypted." },
                    if r.listed { "Everyone sees it in the room list." } else { "Only people with its link find it." }
                );
                widgets::text(ui, theme::para(ui, &state, theme::sans(s.body), p.ink2, 0.0, ui.available_width(), 1.6));
                ui.add_space(16.0);
                widgets::link_field(ui, p, s, "Link to your room", &r.link);
                ui.add_space(-4.0);
                if widgets::small_ctl(ui, p, s, "Copy link", false).clicked() {
                    ui.ctx().copy_text(r.link.clone());
                    self.local_msg = Some(("Link copied.".to_string(), false));
                }
                ui.add_space(18.0 + 8.8);
                if widgets::link(ui, p, s, if r.listed { "Hide it from the room list" } else { "Show it in the room list" }).clicked() {
                    todo = Some(Cmd::PrivListed(!r.listed));
                }
                ui.add_space(6.0);
                // its own name: in the room list and in its link; empty = "<your name>'s room"
                let hint = format!("{}'s room", st.login.as_ref().map(|l| l.name.as_str()).filter(|n| !n.is_empty()).unwrap_or("Your"));
                let label = "Name of your room (in the room list and its link; empty: your name's room)";
                let n = widgets::field_with(ui, p, s, label, &mut self.priv_name, false, 64, &hint, 9.6);
                if widgets::small_ctl(ui, p, s, "Save name", false).clicked() || enter(&n, ui) {
                    let name = self.priv_name.trim().to_string();
                    if name.chars().count() > 32 {
                        self.local_msg = Some((BAD_ROOM_NAME.to_string(), true));
                    } else {
                        todo = Some(Cmd::PrivName(name));
                    }
                }
                ui.add_space(20.0);
            }
            let label = match &room {
                None => "Password for your room (empty: an open room)",
                Some(r) if r.open => "Password (empty: it stays open)",
                Some(_) => "New password (empty: make it open)",
            };
            let a = widgets::field(ui, p, s, label, &mut self.priv_pw, true, 4096);
            let b = widgets::field(ui, p, s, "The same password again", &mut self.priv_pw2, true, 4096);
            if std::mem::take(&mut self.focus) {
                a.request_focus();
            }
            occ(ui, p, s, if room.is_some() {
                "A password nobody can guess is the only lock on this room. Saving a change disconnects everyone in it; they join again."
            } else {
                "A password nobody can guess is the only lock on this room."
            });
            if room.is_none() {
                // chosen when creating it; afterwards the switch below the link
                widgets::checkbox(ui, p, s, "Show it in the room list for everyone (unticked: only people with its link find it)", &mut self.priv_listed);
            }
            save = widgets::primary(ui, p, None, if room.is_some() { "Save" } else { "Create private room" }, !st.busy).clicked() || enter(&a, ui) || enter(&b, ui);
            // what a browser asks in a dialog stands here until it is answered
            if let Some(c) = self.confirm {
                ui.add_space(12.0);
                widgets::text(ui, theme::para(ui, if c == Confirm::Open { PRIV_ASK_OPEN } else { PRIV_ASK_DELETE }, theme::sans(s.small), p.ink, 0.0, ui.available_width(), 1.6));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if widgets::small_ctl(ui, p, s, if c == Confirm::Open { "Make it open" } else { "Delete it" }, true).clicked() {
                        todo = Some(if c == Confirm::Open { Cmd::PrivOpen { listed: self.priv_listed } } else { Cmd::PrivDelete });
                        self.confirm = None;
                    }
                    ui.add_space(8.0);
                    if widgets::small_ctl(ui, p, s, "Cancel", false).clicked() {
                        self.confirm = None;
                    }
                });
            } else {
                let (text, err) = self.card_msg(st);
                msg(ui, p, s, &text, err);
            }
            if room.is_some() && widgets::link_block(ui, p, s, "Delete my private room", true).clicked() {
                self.local_msg = None;
                self.confirm = Some(Confirm::Delete);
            }
            back = widgets::link_block(ui, p, s, "Back", false).clicked();
        });
        if save {
            let was_open = room.as_ref().map(|r| r.open).unwrap_or(false);
            if self.priv_pw != self.priv_pw2 {
                self.say(PW_MISMATCH, true);
            } else if !self.priv_pw.is_empty() {
                todo = Some(Cmd::PrivPassword { password: self.priv_pw.clone(), listed: self.priv_listed });
            } else if was_open {
                self.say(NOTHING_CHANGED, false);
            } else {
                // no password: an open room, after saying what that means
                self.local_msg = None;
                self.confirm = Some(Confirm::Open);
            }
        }
        if let Some(cmd) = todo {
            self.local_msg = None;
            self.send(cmd);
        }
        if back {
            self.open(Card::Join);
        }
    }

    /// "Tell me when someone joins": its own card, the same setting as the icon's menu item.
    fn notify_card(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, st: &State) {
        ui.add_space(16.0);
        widgets::card(ui, p, s, |ui| {
            let label = theme::line(ui, "Tell me when someone joins", theme::mono(s.small), p.ink2, 0.04 * s.small);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(label.size().x, 26.0), Sense::hover());
                ui.painter().galley(pos2(r.min.x, r.center().y - label.size().y / 2.0), label, p.ink2);
                ui.add_space((ui.available_width() - 46.0).max(12.0));
                if widgets::switch(ui, p, st.notify, true).clicked() {
                    self.send(Cmd::Notify(!st.notify));
                }
            });
            // no status line (owner, 2026-11-09), only why "on" does nothing yet
            if st.notify && !st.joined_once {
                ui.add_space(8.0);
                widgets::text(ui, theme::para(ui, "It starts once you have joined the room on this computer.", theme::mono(s.small), p.muted, 0.0, ui.available_width(), 1.6));
            }
        });
    }

    fn copy_link(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, link: &str) {
        let fresh = self.copied.map(|t| t.elapsed().as_secs_f32() < 2.0).unwrap_or(false);
        if widgets::link(ui, p, s, if fresh { "Link copied" } else { "Copy link to this room" }).clicked() {
            ui.ctx().copy_text(link.to_string());
            self.copied = Some(Instant::now());
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(2));
        }
    }

    /// .rsel: the room drop-down, the chosen room with its head count and badges.
    fn room_select(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, st: &State) {
        let Some(room) = self.room(st).cloned() else { return };
        let badges = room_badges(ui, p, &room);
        let bsize = Badge::row_size(&badges);
        let meta = people_text(&room);
        let name_h = 16.0 * 1.3;
        let meta_h = if meta.is_some() { s.small * 1.3 + 1.0 } else { 0.0 };
        let under = s.narrow && !badges.is_empty();
        let h = (name_h + meta_h + if under { 5.0 + bsize.y } else { 0.0 } + 16.0).max(52.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        let popup = ui.id().with("rooms");
        let open = ui.memory(|m| m.is_popup_open(popup)) || (self.hooks.open == "rooms" && st.phase == Phase::Idle);
        if open {
            ui.painter().rect_stroke(rect, 10, Stroke::new(3.0_f32, alpha(p.seal, 0.18)), StrokeKind::Outside);
        }
        ui.painter().rect_filled(rect, 10, p.surface2);
        let border = if open { p.seal } else if resp.hovered() { p.muted } else { p.control };
        ui.painter().rect_stroke(rect, 10, Stroke::new(1.0_f32, border), StrokeKind::Inside);
        let left = rect.min.x + 16.0;
        let right = rect.max.x - 15.2 - 12.0;
        let text_room = if under || badges.is_empty() { right - 12.0 - left } else { right - 12.0 - bsize.x - 12.0 - left };
        let content_h = name_h + meta_h + if under { 5.0 + bsize.y } else { 0.0 };
        let top = rect.center().y - content_h / 2.0;
        let g = widgets::clipped(ui, &room.name, theme::sans(16.0), p.ink, 0.0, text_room);
        ui.painter().galley(pos2(left, top + (name_h - g.size().y) / 2.0), g, p.ink);
        if let Some((t, busy)) = &meta {
            paint_meta(ui, p, s, pos2(left, top + name_h + 1.0), t, *busy);
        }
        if under {
            Badge::paint_row(ui, &badges, pos2(left, top + name_h + meta_h + 5.0 + bsize.y / 2.0));
        } else if !badges.is_empty() {
            Badge::paint_row(ui, &badges, pos2(right - 12.0 - bsize.x, rect.center().y));
        }
        widgets::chevron(ui, pos2(rect.max.x - 15.2 - 6.0, rect.center().y), p.ink2, open);
        if resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        if self.hooks.open == "rooms" && st.phase == Phase::Idle && !ui.memory(|m| m.is_popup_open(popup)) {
            ui.memory_mut(|m| m.open_popup(popup));
        }
        let mut picked = None;
        egui::popup_below_widget(ui, popup, &resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
            ui.set_min_width(rect.width() - 14.0);
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                for r in &st.rooms {
                    let badges = room_badges(ui, p, r);
                    let bsize = Badge::row_size(&badges);
                    let meta = people_text(r);
                    let meta_h = if meta.is_some() { s.small * 1.3 + 1.0 } else { 0.0 };
                    let under = s.narrow && !badges.is_empty();
                    let content = name_h + meta_h + if under { 5.0 + bsize.y } else { 0.0 };
                    let (row, rr) = ui.allocate_exact_size(vec2(ui.available_width(), content + 19.8), Sense::click());
                    let chosen = r.id == room.id;
                    if chosen {
                        ui.painter().rect_filled(row, 8, mix(p.seal, if rr.hovered() { 0.18 } else { 0.13 }, p.surface));
                    } else if rr.hovered() {
                        ui.painter().rect_filled(row, 8, mix(p.ink, 0.07, p.surface));
                    }
                    if chosen {
                        widgets::icon(ui, icons::check(), Rect::from_center_size(pos2(row.min.x + 12.0 + 8.0, row.center().y), vec2(16.0, 16.0)), p.seal);
                    }
                    let left = row.min.x + 12.0 + 16.0 + 12.0;
                    let room_w = if under || badges.is_empty() { row.max.x - 12.0 - left } else { row.max.x - 12.0 - bsize.x - 12.0 - left };
                    let top = row.center().y - content / 2.0;
                    let color = if chosen { Color32::WHITE } else { p.ink };
                    let g = widgets::clipped(ui, &r.name, theme::sans(16.0), color, 0.0, room_w);
                    ui.painter().galley(pos2(left, top + (name_h - g.size().y) / 2.0), g, color);
                    if let Some((t, busy)) = &meta {
                        paint_meta(ui, p, s, pos2(left, top + name_h + 1.0), t, *busy);
                    }
                    if under {
                        Badge::paint_row(ui, &badges, pos2(left, top + name_h + meta_h + 5.0 + bsize.y / 2.0));
                    } else if !badges.is_empty() {
                        Badge::paint_row(ui, &badges, pos2(row.max.x - 12.0 - bsize.x, row.center().y));
                    }
                    if rr.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        picked = Some(r.id.clone());
                    }
                }
            });
        });
        if let Some(id) = picked {
            self.room_id = id;
            self.send(Cmd::ClearJoinMsg);
            self.password.clear();
            ui.memory_mut(|m| m.close_popup());
        }
    }

    /// #room: who is here, your options, Mute and Leave; for a moderator the small buttons on each row.
    fn room_card(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, st: &State) {
        widgets::card(ui, p, s, |ui| {
            // .roomhead
            let ok = st.phase == Phase::Connected;
            let status = theme::line(ui, if ok { "CONNECTED" } else { "RECONNECTING…" }, theme::mono(s.small), p.ink2, 0.08 * s.small);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), s.small * 1.6), Sense::hover());
            let dot = pos2(rect.min.x + 3.5, rect.center().y);
            let c = if ok { p.verify } else { p.seal };
            ui.painter().circle_filled(dot, 6.5, alpha(c, 0.2));
            ui.painter().circle_filled(dot, 3.5, c);
            let sx = rect.min.x + 7.0 + 0.7 * s.small;
            let after = sx + status.size().x;
            ui.painter().galley(pos2(sx, rect.center().y - status.size().y / 2.0), status, p.ink2);
            let title = widgets::clipped(ui, &st.room_name.to_uppercase(), theme::mono(s.small), p.ink, 0.08 * s.small, (rect.max.x - after - 12.0).max(40.0));
            ui.painter().galley(pos2(rect.max.x - title.size().x, rect.center().y - title.size().y / 2.0), title, p.ink);
            ui.add_space(14.0);
            if st.e2ee {
                ui.add_space(-4.0);
                let note = "End-to-end encrypted: only people with this room's password can hear it.";
                let g = theme::para(ui, note, theme::sans(s.small), p.verify, 0.0, ui.available_width() - 0.85 * s.small - 0.5 * s.small, 1.6);
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y), Sense::hover());
                let side = 0.85 * s.small;
                widgets::icon(ui, icons::lock(), Rect::from_min_size(pos2(r.min.x, r.min.y + (s.small * 1.6 - side) / 2.0), Vec2::splat(side)), p.verify);
                ui.painter().galley(pos2(r.min.x + side + 0.5 * s.small, r.min.y), g, p.verify);
                ui.add_space(14.0);
            }
            if !st.room_link.is_empty() {
                ui.add_space(-4.0);
                self.copy_link(ui, p, s, &st.room_link);
                ui.add_space(14.0);
            }
            self.options(ui, p, s, st);
            ui.add_space(12.0);
            let mut act: Option<(RowClick, usize)> = None;
            for (i, person) in st.people.iter().enumerate() {
                if i > 0 {
                    ui.add_space(8.0);
                }
                let m = self.meters.get(&person.identity);
                // a moderator's buttons: never on yourself, never on the owner account; a self-muted person stays in control
                let can = st.moderator && !person.me && !person.protected;
                let mute_pill = if !can {
                    None
                } else if !person.muted {
                    Some("Mute")
                } else if st.unmutable.contains(&person.identity) {
                    Some("Unmute")
                } else {
                    None
                };
                let row = Row {
                    id: &person.identity,
                    name: &person.name,
                    me: person.me,
                    speaking: person.speaking,
                    muted: person.muted,
                    lvl: m.map(|m| &m.lvl),
                    avg: m.map(|m| m.avg).unwrap_or(0.0),
                    mute_pill,
                    kick_pill: can,
                };
                let (click, avatar) = widgets::person(ui, p, s, &row);
                match avatar {
                    Some(at) => self.avatars.insert(person.identity.clone(), at),
                    None => self.avatars.remove(&person.identity),
                };
                if let Some(click) = click {
                    act = Some((click, i));
                }
            }
            if let Some((click, i)) = act {
                let person = &st.people[i];
                match click {
                    RowClick::Mute => self.send(Cmd::Moderate { action: if person.muted { "unmute" } else { "mute" }, identity: person.identity.clone() }),
                    RowClick::Kick => self.kick_ask = Some((person.identity.clone(), person.name.clone())),
                }
            }
            // what a browser asks in a dialog: "Remove <name> from the room?"
            if let Some((identity, name)) = self.kick_ask.clone() {
                if st.people.iter().any(|x| x.identity == identity) {
                    ui.add_space(12.0);
                    widgets::text(ui, theme::para(ui, &format!("Remove {name} from the room?"), theme::sans(s.small), p.ink, 0.0, ui.available_width(), 1.6));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if widgets::small_ctl(ui, p, s, "Remove", true).clicked() {
                            self.send(Cmd::Moderate { action: "kick", identity: identity.clone() });
                            self.kick_ask = None;
                        }
                        ui.add_space(8.0);
                        if widgets::small_ctl(ui, p, s, "Cancel", false).clicked() {
                            self.kick_ask = None;
                        }
                    });
                } else {
                    self.kick_ask = None; // they left meanwhile
                }
            }
            ui.add_space(16.0);
            // .controls
            let w = (ui.available_width() - 10.0) / 2.0;
            ui.horizontal(|ui| {
                let (icon, label, kind) = if st.muted { (icons::mic_off(), "Unmute", Ctl::Off) } else { (icons::mic(), "Mute", Ctl::Plain) };
                if widgets::ctl(ui, p, Some(icon), label, kind, w).clicked() {
                    self.send(Cmd::Mute(!st.muted));
                }
                ui.add_space(10.0);
                if widgets::ctl(ui, p, Some(icons::leave()), "Leave", Ctl::Danger, w).clicked() {
                    self.send(Cmd::Leave);
                }
            });
            if !st.room_msg.is_empty() {
                msg(ui, p, s, &st.room_msg, true);
            } else {
                msg(ui, p, s, &st.room_info, false);
            }
        });
    }

    /// .opts: your options, folded above the people.
    fn options(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, st: &State) {
        let open = self.settings.options_open || self.hooks.open == "options" || self.hooks.open == "mic";
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        let round = if open { CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 } } else { CornerRadius::same(10) };
        if open {
            ui.painter().rect_stroke(rect, round, Stroke::new(3.0_f32, alpha(p.seal, 0.18)), StrokeKind::Outside);
        }
        ui.painter().rect_filled(rect, round, p.surface2);
        ui.painter().rect_stroke(rect, round, Stroke::new(1.0_f32, if open { p.seal } else if resp.hovered() { p.muted } else { p.control }), StrokeKind::Inside);
        widgets::icon(ui, icons::options(), Rect::from_center_size(pos2(rect.min.x + 16.0 + 10.0, rect.center().y), vec2(20.0, 20.0)), p.seal);
        let quality = self.settings.quality.min(2);
        let ns = self.settings.ns.min(2);
        // folded, its line shows your settings, e.g. "48 kbit/s · Strong · 50%"
        let summary = format!("{} kbit/s · {} · {}%", BITRATES[quality] / 1000, ["Off", "Standard", "Strong"][ns], self.settings.volume);
        let left = rect.min.x + 16.0 + 20.0 + 12.0;
        let room = rect.max.x - 15.2 - 12.0 - 12.0 - left;
        let title = theme::line(ui, "Options", theme::sans(16.0), p.ink, 0.0);
        let sum = widgets::clipped(ui, &summary, theme::mono(s.small), p.muted, 0.0, room);
        let block = 16.0 * 1.3 + 1.0 + s.small * 1.3;
        let top = rect.center().y - block / 2.0;
        ui.painter().galley(pos2(left, top + (16.0 * 1.3 - title.size().y) / 2.0), title, p.ink);
        ui.painter().galley(pos2(left, top + 16.0 * 1.3 + 1.0 + (s.small * 1.3 - sum.size().y) / 2.0), sum, p.muted);
        widgets::chevron(ui, pos2(rect.max.x - 15.2 - 6.0, rect.center().y), p.ink2, open);
        if resp.clicked() {
            self.settings.options_open = !self.settings.options_open;
            self.settings.save();
        }
        if !open {
            return;
        }
        // .opts-body
        let body = egui::Frame::new()
            .fill(p.surface2)
            .stroke(Stroke::new(1.0_f32, p.seal))
            .corner_radius(CornerRadius { nw: 0, ne: 0, sw: 10, se: 10 })
            .inner_margin(egui::Margin { left: 16, right: 16, top: 2, bottom: 16 })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let label = |ui: &mut Ui, t: &str| theme::line(ui, t, theme::mono(s.small), p.ink2, 0.04 * s.small);
                let note = |ui: &mut Ui, t: &str| {
                    ui.add_space(8.0);
                    widgets::text(ui, theme::para(ui, t, theme::mono(s.small), p.muted, 0.0, ui.available_width(), 1.6));
                };
                // your microphone
                if !st.mics.is_empty() {
                    ui.add_space(14.0);
                    let g = label(ui, "Your microphone");
                    widgets::text(ui, g);
                    ui.add_space(8.0);
                    let names: Vec<String> = st.mics.iter().map(|m| m.1.clone()).collect();
                    let chosen = st.mic.as_ref().and_then(|id| st.mics.iter().position(|m| &m.0 == id)).unwrap_or(0);
                    if let Some(i) = widgets::picker(ui, p, s, "mic", &names, chosen, self.hooks.open == "mic") {
                        let id = st.mics[i].0.clone();
                        self.settings.mic = Some(id.clone());
                        self.settings.save();
                        self.send(Cmd::Mic(Some(id)));
                    }
                }
                // your mic quality
                ui.add_space(14.0);
                let g = label(ui, "Your mic quality");
                if let Some(i) = label_and_segments(ui, p, s, g, &["Saver", "Standard", "High"], quality, &[true, true, true]) {
                    self.settings.quality = i;
                    self.settings.save();
                    self.send(Cmd::Bitrate(BITRATES[i]));
                }
                let kbit = format!("{} kbit/s", BITRATES[self.settings.quality.min(2)] / 1000);
                note(ui, &if self.settings.quality != st_quality(st, self.settings.quality) { format!("{kbit} from your next join") } else { kbit });
                // noise suppression
                ui.add_space(14.0);
                let g = label(ui, "Noise suppression");
                if let Some(i) = label_and_segments(ui, p, s, g, &["Off", "Standard", "Strong"], ns, &[true, true, true]) {
                    self.settings.ns = i;
                    self.settings.save();
                    self.send(Cmd::NoiseSuppression(Ns::from_index(i)));
                }
                note(ui, [
                    "Nothing is filtered: for music or a quiet room.",
                    "This app's filter: steady noise like a fan.",
                    "Keeps your voice, drops typing, fans and traffic. Runs on this device.",
                ][self.settings.ns.min(2)]);
                // how loud the others are: a slider between its label and the number
                ui.add_space(14.0);
                let g = label(ui, "Volume");
                let num = theme::line(ui, &format!("{}%", self.settings.volume), theme::mono(s.small), p.ink2, 0.0);
                let num_w = theme::line(ui, "100%", theme::mono(s.small), p.ink2, 0.0).size().x.max(4.5 * 0.5 * s.small);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(g.size().x, 26.0), Sense::hover());
                    ui.painter().galley(pos2(r.min.x, r.center().y - g.size().y / 2.0), g, Color32::WHITE);
                    ui.add_space(12.0);
                    let width = (ui.available_width() - 12.0 - num_w).max(60.0);
                    let mut v = self.settings.volume;
                    if widgets::slider(ui, p, &mut v, width, true) {
                        self.settings.volume = v;
                        self.settings.save();
                        self.send(Cmd::Volume(v));
                    }
                    ui.add_space(12.0);
                    let (r, _) = ui.allocate_exact_size(vec2(num_w, 26.0), Sense::hover());
                    ui.painter().galley(pos2(r.max.x - num.size().x, r.center().y - num.size().y / 2.0), num, p.ink2);
                });
            });
        // the body hangs under the button in one frame: no line between them
        let seam = Rect::from_min_max(pos2(body.response.rect.min.x + 1.0, rect.max.y - 1.0), pos2(body.response.rect.max.x - 1.0, rect.max.y + 1.0));
        ui.painter().rect_filled(seam, 0, p.surface2);
    }

    /// Bench screenshots: log in and join by itself, open a card, take a picture of the window, leave.
    fn test_aids(&mut self, ctx: &egui::Context, st: &State) {
        if let Some((user, password)) = self.hooks.auto_login.clone() {
            if !self.auto_logged && st.rooms_loaded {
                self.auto_logged = true;
                self.send(Cmd::Login { user, password, remember: false });
            }
        }
        let ready = st.rooms_loaded && (self.hooks.auto_login.is_none() || st.login.is_some());
        if ready && !self.opened {
            self.opened = true;
            match self.hooks.open.as_str() {
                "login" => self.open(Card::Login),
                "account" => {
                    self.open(Card::Account);
                    self.acc_name = st.login.as_ref().map(|l| l.name.clone()).unwrap_or_default();
                }
                "private" => {
                    self.open(Card::Private);
                    self.send(Cmd::PrivLoad);
                }
                "owner" => {
                    self.open(Card::Owner);
                    self.send(Cmd::DashLoad);
                }
                _ => {}
            }
        }
        if let Some((room, name, pw)) = self.hooks.auto_join.clone() {
            if ready && !self.auto_joined && st.phase == Phase::Idle {
                self.auto_joined = true;
                if let Some(r) = st.rooms.iter().find(|r| r.name == room) {
                    self.room_id = r.id.clone();
                }
                self.name = name;
                self.password = pw;
                self.join(st);
            }
        }
        let Some(path) = self.hooks.shot.clone() else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        if !self.shot_asked && self.started.elapsed().as_secs_f64() >= self.hooks.shot_at {
            self.shot_asked = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        let image = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = image {
            let [w, h] = image.size;
            let saved = image::RgbaImage::from_raw(w as u32, h as u32, image.as_raw().to_vec()).map(|im| im.save(&path));
            log::info!("screenshot {}x{} to {}: {:?}", w, h, path.display(), saved.map(|r| r.is_ok()));
            self.send(Cmd::Leave);
            self.quitting = true; // really end, not into the notification area
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// The quality the room was joined with: the session applies a change from the next join on.
fn st_quality(st: &State, chosen: usize) -> usize {
    if st.phase == Phase::Idle { chosen } else { BITRATES.iter().position(|b| *b == st.joined_bitrate).unwrap_or(chosen) }
}

/// A label with its segmented control: on one line when both fit (label left, control right), else the
/// control under the label, as the page's flex row wraps.
fn label_and_segments(ui: &mut Ui, p: &Pal, s: &Sz, label: std::sync::Arc<egui::Galley>, names: &[&str], selected: usize, enabled: &[bool]) -> Option<usize> {
    let pad_x = 0.95 * s.small;
    let seg_w: f32 = names.iter().map(|n| theme::line(ui, n, theme::mono(s.small), p.ink2, 0.04 * s.small).size().x + 2.0 * pad_x).sum::<f32>() + 8.0;
    if label.size().x + 12.0 + seg_w <= ui.available_width() {
        let mut out = None;
        ui.horizontal(|ui| {
            let h = (s.small * 1.6 + 0.8 * s.small).round() + 8.0;
            let (r, _) = ui.allocate_exact_size(vec2(label.size().x, h), Sense::hover());
            ui.painter().galley(pos2(r.min.x, r.center().y - label.size().y / 2.0), label, Color32::WHITE);
            ui.add_space(ui.available_width() - seg_w);
            out = widgets::segmented(ui, p, s, names, selected, enabled);
        });
        out
    } else {
        widgets::text(ui, label);
        ui.add_space(8.0);
        widgets::segmented(ui, p, s, names, selected, enabled)
    }
}

/// What the room is (the page's roomBadges): not what this visitor must type.
fn room_badges(ui: &Ui, p: &Pal, r: &RoomInfo) -> Vec<Badge> {
    let mut b = Vec::new();
    if r.kind == "private" {
        b.push(Badge::new(ui, p, Hue::Private, "Private"));
        b.push(if r.e2ee { Badge::new(ui, p, Hue::Lock, "Encrypted") } else { Badge::new(ui, p, Hue::Open, "Open") });
    } else if r.kind == "owner" {
        b.push(if r.e2ee {
            Badge::new(ui, p, Hue::Lock, "Encrypted")
        } else if r.own {
            Badge::new(ui, p, Hue::Lock, "Password")
        } else {
            Badge::new(ui, p, Hue::Open, "Open")
        });
    } else if r.pw {
        b.push(Badge::new(ui, p, Hue::Lock, "Password"));
    }
    if r.unlisted {
        b.push(Badge::new(ui, p, Hue::Quiet, "Unlisted"));
    }
    if r.mine {
        b.push(Badge::new(ui, p, Hue::Quiet, "Yours"));
    }
    b
}

/// "2 people in it" under a room's name; the site tells the count only to logged-in people.
fn people_text(r: &RoomInfo) -> Option<(String, bool)> {
    r.people.map(|n| match n {
        0 => ("Nobody in it".to_string(), false),
        1 => ("1 person in it".to_string(), true),
        n => (format!("{n} people in it"), true),
    })
}

fn paint_meta(ui: &Ui, p: &Pal, s: &Sz, at: Pos2, text: &str, busy: bool) {
    let mut x = at.x;
    let g = theme::line(ui, text, theme::sans(s.small), if busy { p.ink2 } else { p.muted }, 0.0);
    let mid = at.y + s.small * 1.3 / 2.0;
    if busy {
        ui.painter().circle_filled(pos2(x + 3.5, mid), 6.5, alpha(p.verify, 0.2));
        ui.painter().circle_filled(pos2(x + 3.5, mid), 3.5, p.verify);
        x += 7.0 + 0.45 * s.small;
    }
    ui.painter().galley(pos2(x, mid - g.size().y / 2.0), g, p.muted);
}

/// .credit: "provided by entrosana", and the link to the security page.
fn credit(ui: &mut Ui, p: &Pal) {
    ui.add_space(26.0);
    let by = theme::line(ui, "provided by", theme::mono(12.48), p.muted, 0.06 * 12.48);
    let name = theme::line(ui, "entrosana", theme::mono(16.8), p.ink2, 0.0);
    let logo = 1.9 * 16.8;
    let total = by.size().x + 0.6 * 12.48 + logo + 0.34 * 16.8 + name.size().x;
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), logo), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let mut x = rect.center().x - total / 2.0;
    ui.painter().galley(pos2(x, rect.center().y - by.size().y / 2.0), by.clone(), p.muted);
    x += by.size().x + 0.6 * 12.48;
    widgets::icon(ui, icons::entrosana(), Rect::from_min_size(pos2(x, rect.min.y), Vec2::splat(logo)), p.seal);
    x += logo + 0.34 * 16.8;
    let color = if resp.hovered() { p.seal } else { p.ink2 };
    let name = theme::line(ui, "entrosana", theme::mono(16.8), color, 0.0);
    ui.painter().galley(pos2(x, rect.center().y - name.size().y / 2.0), name, color);
    if resp.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab("https://entrosana.com"));
    }
    ui.add_space(14.0);
    let g = theme::line(ui, "Security and data", theme::mono(12.48), p.muted, 0.06 * 12.48);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y + 4.0), Sense::click());
    let link = Rect::from_min_size(pos2(r.center().x - g.size().x / 2.0, r.min.y), g.size());
    let hot = resp.hover_pos().map(|pos| link.expand(4.0).contains(pos)).unwrap_or(false);
    let color = if hot { p.ink2 } else { p.muted };
    let g = theme::line(ui, "Security and data", theme::mono(12.48), color, 0.06 * 12.48);
    ui.painter().galley(link.min, g, color);
    ui.painter().hline(link.x_range(), link.max.y + 2.0, Stroke::new(1.0_f32, color));
    if hot {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        if resp.clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab("https://voice.entrosana.com/security"));
        }
    }
}

/// The page's ground: a faint glow from the top left in the seal colour, one from the top right in
/// the green, one from below, over the flat background (style.css, body).
fn background(ui: &Ui, p: &Pal, rect: Rect) {
    let (w, h) = (rect.width(), rect.height());
    let top = Rect::from_min_max(rect.min, pos2(rect.max.x, rect.min.y + 558.0_f32.min(h)));
    let mut mesh = egui::Mesh::default();
    let c0 = mix(p.seal, 0.03, p.bg);
    mesh.colored_vertex(top.left_top(), c0);
    mesh.colored_vertex(top.right_top(), c0);
    mesh.colored_vertex(top.right_bottom(), p.bg);
    mesh.colored_vertex(top.left_bottom(), p.bg);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
    glow(ui, pos2(rect.min.x + 0.18 * w, rect.min.y - 0.08 * h), vec2(1.2 * w * 0.72, 0.92 * h * 0.72), alpha(p.seal, 0.15));
    glow(ui, pos2(rect.min.x + 0.90 * w, rect.min.y - 0.05 * h), vec2(0.92 * w * 0.74, 0.82 * h * 0.74), alpha(p.verify, 0.10));
    glow(ui, pos2(rect.min.x + 0.50 * w, rect.min.y + 1.22 * h), vec2(1.5 * w * 0.74, 1.3 * h * 0.74), alpha(p.seal, 0.09));
}

/// A soft ellipse of colour that fades to nothing at its edge (a CSS radial-gradient).
fn glow(ui: &Ui, center: Pos2, radii: Vec2, color: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, color);
    let n = 64;
    for i in 0..=n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(center + vec2(a.cos() * radii.x, a.sin() * radii.y), Color32::TRANSPARENT);
    }
    for i in 1..=n {
        mesh.add_triangle(0, i, i + 1);
    }
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// The page's ground has a fine noise over it (an SVG turbulence, blended softly), which also lifts it
/// a little. Here: a 160 px tile of white specks at 0 to 8 % opacity, one texel per screen pixel.
fn grain_texture(ctx: &egui::Context) -> egui::TextureHandle {
    let mut seed: u32 = 0x2bd4_e8a1;
    let pixels: Vec<Color32> = (0..160 * 160)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let a = ((seed >> 24) as u32 * 21 / 256) as u8;
            Color32::from_rgba_premultiplied(a, a, a, a)
        })
        .collect();
    let image = egui::ColorImage { size: [160, 160], pixels };
    let options = egui::TextureOptions {
        magnification: egui::TextureFilter::Nearest,
        minification: egui::TextureFilter::Nearest,
        wrap_mode: egui::TextureWrapMode::Repeat,
        mipmap_mode: None,
    };
    ctx.load_texture("grain", image, options)
}
