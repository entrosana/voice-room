//! The window: the current Voice Room's page, rebuilt (site/index.php, site/style.css, site/app.js),
//! plus the mark that tells this app from the current one: "native rust build", small, beside the title.
use std::{
    collections::{HashMap, HashSet},
    sync::OnceLock,
    time::Instant,
};

use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, CursorIcon, Key, Pos2, Rect, Sense, Shadow, Stroke, StrokeKind, Ui, Vec2};

use crate::ground::Ground;
use crate::{
    api::RoomInfo,
    levels::{self, Levels, Ring},
    mic_keys::Hold,
    session::{room_token, Cmd, Handle, Nav, Ns, Phase, State},
    settings::Settings,
    theme::{self, alpha, mix, Pal, Sz},
    tray::Tray,
    widgets::{self, boxes, icons, Badge, Ctl, Hue, LogoLive, Row, RowClick, HALF},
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
// contacts and calls (CALLS.md)
const RING_PW: &str = "Enter the room's password first.";
const NO_CONTACTS: &str = "No contacts yet.";
const NO_CONTACTS_ROOM: &str = "No contacts yet. Add them under Contacts in your name's menu, outside the room.";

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
    /// Calls on the bench: answer a ring by itself; in a room, call these contacts (names, "|" between).
    pub auto_answer: bool,
    pub auto_call: Vec<String>,
    /// Only the ground is drawn (the picture test/ground.sh lays beside a browser's).
    pub ground_test: bool,
    /// The update on the bench (test/update.js): "Update" is clicked by itself once a version is on offer.
    pub auto_update: bool,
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
    /// The address book (CALLS.md).
    Contacts,
}

/// What a browser would ask in a dialog; here the question stands in the card.
#[derive(Clone, Copy, PartialEq)]
enum Confirm {
    Open,
    Delete,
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
    /// The stale address book was asked for again (once per stale spell; see `topbar`).
    book_asked: bool,
    /// The bench's "Update" click was made (Hooks::auto_update): once.
    update_sent: bool,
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
    // the rings and the header ring, as their clock last looked at them (levels.rs), and that look's number
    rings: HashMap<String, Ring>,
    logo: LogoLive,
    look: u64,
    was_in_room: bool,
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
    /// The page's ground, and how far the page was scrolled in the frame before (its top gradient scrolls).
    ground: Ground,
    scrolled: f32,
    /// The last room link (State::link_pick) the window has turned to.
    link_seen: u64,
    // the address book: the name to add, "Remove <name>?" (id, name)
    book_add: String,
    remove_ask: Option<(String, String)>,
    // in a room: the contacts to call, ticked
    call_pick: bool,
    picked: HashSet<String>,
    // a call that rings for you: its id (a new one empties the field), an encrypted room's password
    ring_seen: String,
    ring_pw: String,
    // bench aids: the call answered by itself, the contacts called by themselves
    auto_answered: String,
    auto_called: bool,
}

impl App {
    pub fn new(session: Handle, tray: Tray, settings: Settings, site: String, hooks: Hooks) -> Self {
        // the room chosen last time stays in the list even when it is unlisted or someone's private room;
        // a room link given at start (VoiceRoomNative.exe "https://voice.entrosana.com/#games") is opened
        let _ = session.tx.send(Cmd::KeepRoom(settings.room.clone()));
        if let Some(token) = std::env::args().skip(1).find_map(|a| room_token(&a, &site)) {
            let _ = session.tx.send(Cmd::RoomLink(token));
        }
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
            book_asked: false,
            update_sent: false,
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
            rings: HashMap::new(),
            logo: LogoLive::default(),
            look: 0,
            was_in_room: false,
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
            ground: Ground::default(),
            scrolled: 0.0,
            link_seen: 0,
            book_add: String::new(),
            remove_ask: None,
            call_pick: false,
            picked: HashSet::new(),
            ring_seen: String::new(),
            ring_pw: String::new(),
            auto_answered: String::new(),
            auto_called: false,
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

    /// The rings as their clock last looked at them (levels.rs: every 33 ms, as the page): everyone's
    /// bars, the header ring, and who whistles, for the birds. The window only draws what it finds.
    fn look(&mut self, st: &State, now: f64) {
        let Ok(lv) = self.session.levels.lock().map(|l| l.clone()) else { return };
        if lv.tick != self.look {
            self.look = lv.tick;
            new_look(st, &lv);
        }
        let window = self.window;
        self.birds.keep(|who| st.people.iter().any(|x| x.identity == who));
        for person in &st.people {
            let whistle = lv.whistles.get(&person.identity).copied().unwrap_or_default();
            self.birds.whistle(&person.identity, whistle, lv.tick, self.avatars.get(&person.identity).copied(), window, now);
        }
        self.logo = lv.logo;
        self.rings = lv.rings;
    }

    /// The room's keys, as on the page (site/app.js, "keys"): M mutes and unmutes; while you are muted, the
    /// space bar talks for as long as it is held. Not while you type and not together with Ctrl, Alt or the
    /// Windows key; and where Tab has taken the keyboard to a button or a list, the space bar presses that
    /// one, as everywhere. What a key does to the microphone is the room thread's to say (mic_keys.rs): here
    /// they are only passed on, in the order they came. A release is always passed on, and so is the window
    /// losing the keyboard (the release would go to another window): a hold never outlasts its key.
    fn keys(&mut self, ctx: &egui::Context, in_room: bool) {
        if !in_room {
            return;
        }
        let at = ctx.memory(|m| m.focused());
        let typing = at.is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some());
        let walked = at.is_some() && !typing;
        let cmds: Vec<Cmd> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. } if !typing && !(modifiers.ctrl || modifiers.alt || modifiers.command || modifiers.mac_cmd) => match key {
                        egui::Key::M => Some(Cmd::MuteFlip),
                        egui::Key::Space if !walked => Some(Cmd::Talk(Hold::Window, true)),
                        _ => None,
                    },
                    egui::Event::Key { key: egui::Key::Space, pressed: false, .. } | egui::Event::WindowFocused(false) => Some(Cmd::Talk(Hold::Window, false)),
                    _ => None,
                })
                .collect()
        });
        for cmd in cmds {
            self.send(cmd);
        }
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
        boxes::begin();
        // the page's lighter look where the system asks for light, its darker one otherwise
        let light = self.hooks.light.unwrap_or(ctx.system_theme() == Some(egui::Theme::Light));
        let p = theme::pal(light);
        let nav = self.session.state.lock().ok().and_then(|mut s| s.nav.take());
        let st = self.session.state.lock().map(|s| s.clone()).unwrap_or_default();
        if st.link_pick.0 > self.link_seen {
            // a room link was opened: its room is now the chosen one
            self.link_seen = st.link_pick.0;
            self.room_id = st.link_pick.1.clone();
            self.settings.room = self.room_id.clone();
            self.settings.save();
            self.password.clear();
            self.card = Card::Join;
        }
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
        if self.hooks.ground_test {
            egui::CentralPanel::default().frame(egui::Frame::new().fill(p.bg)).show(ctx, |ui| {
                self.ground.paint(ui, &p, ui.max_rect(), 0.0);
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
        if st.login.is_none() && matches!(self.card, Card::Account | Card::Private | Card::Owner | Card::Contacts) {
            self.card = Card::Join;
        }
        if st.login.is_none() || !matches!(st.phase, Phase::Connected | Phase::Reconnecting) {
            self.call_pick = false;
        }
        self.closing(ctx);

        // never taller than the screen's work area (the current app: 94 % of it), and inside it with the title bar.
        // The window opens 880 points tall, centred on the whole screen: on a small one (1920x1080 at 150 % = 720
        // points) its top was above the screen, and only shrinking it left it there (the owner, 0.6.5: «why is
        // the app apearing cut off»). So it is fitted to the work area (without the taskbar) and moved into it.
        if !self.sized && (std::env::var_os("VOICEROOM_SCALE").is_some() || std::env::var_os("VOICEROOM_HEIGHT").is_some()) {
            self.sized = true; // an enlarged test window keeps its size
        }
        if !self.sized {
            if let Some(area) = work_area(ctx) {
                self.sized = true;
                let h = (area.height() * 0.94 - 40.0).min(880.0).max(400.0);
                let size = vec2(470.0, h);
                if h < 880.0 {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
                }
                let frame = vec2(16.0, 40.0); // borders and title bar, roughly
                let want = pos2(area.center().x - (size.x + frame.x) / 2.0, (area.center().y - (size.y + frame.y) / 2.0).max(area.top()));
                let off = ctx.input(|i| i.viewport().outer_rect).map(|o| o.top() < area.top() || o.bottom() > area.bottom() + 1.0).unwrap_or(true);
                if h < 880.0 || off {
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(want));
                    log::info!("window: {}x{} points, moved into the work area {}x{} at {},{}", size.x, h.round(), area.width().round(), area.height().round(), want.x.round(), want.y.round());
                }
            }
        }

        let in_room = matches!(st.phase, Phase::Connected | Phase::Reconnecting);
        self.keys(ctx, in_room);
        if in_room {
            self.look(&st, ctx.input(|i| i.time));
        } else if self.was_in_room {
            self.rings.clear();
            self.logo = LogoLive::default();
            self.look = 0;
            self.kick_ask = None;
            self.birds.clear();
            self.avatars.clear();
        }
        self.was_in_room = in_room;
        self.window = ctx.screen_rect();

        egui::CentralPanel::default().frame(egui::Frame::new().fill(p.bg)).show(ctx, |ui| {
            let full = ui.max_rect();
            self.ground.paint(ui, &p, full, self.scrolled);
            let s = theme::sz(full.width());
            let page = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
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
                        // a call that rings for you comes first, in a room and outside one
                        if st.ring.is_some() {
                            self.ring_card(ui, &p, &s, &st);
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
                                Card::Contacts => self.contacts_card(ui, &p, &s, &st),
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
            self.scrolled = page.state.offset.y;
        });

        if self.birds.draw(ctx, &p, ctx.input(|i| i.time), self.kick_ask.is_some()) {
            ctx.request_repaint(); // birds in the air: every frame
        }
        // the rings and the header ring: their clock asks for a frame after each look that moved them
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

/// New looks at the rings that the window drew since the frame log last wrote.
static NEW_LOOKS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Test aid (VOICEROOM_FRAME_LOG=1): once a second, how many frames were drawn, how long they took, and
/// how many of them showed a new look at the rings.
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
        let looks = NEW_LOOKS.swap(0, std::sync::atomic::Ordering::Relaxed);
        log::info!("frames: {} a second, each {:.1} ms of work on average, at most {:.1} ms; {} of them with a new look at the rings", s.1, s.2 / s.1 as f32, s.3, looks);
        *s = (Some(Instant::now()), 0, 0.0, 0.0);
    }
}

/// The window draws a look at the rings it has not drawn before: counted for the log (levels::pace_line,
/// the frame log), and with VOICEROOM_LEVELS_LOG=file (a test aid) written out as "unix ms, name,
/// average level, number of the look, the 20 bars", to compare the rings' movement over time and their
/// shape with the web app's (test/reactrun.sh).
fn new_look(st: &State, lv: &Levels) {
    use std::io::Write as _;
    NEW_LOOKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if let Ok(mut p) = levels::PACE.lock() {
        p.drawn += 1;
    }
    static FILE: OnceLock<Option<std::sync::Mutex<std::fs::File>>> = OnceLock::new();
    let file = FILE.get_or_init(|| {
        let path = std::env::var_os("VOICEROOM_LEVELS_LOG")?;
        std::fs::OpenOptions::new().create(true).append(true).open(path).ok().map(std::sync::Mutex::new)
    });
    let Some(file) = file else { return };
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let mut out = String::new();
    for person in &st.people {
        if let Some(r) = lv.rings.get(&person.identity) {
            let bars: Vec<String> = r.lvl.iter().map(|l| format!("{l:.4}")).collect();
            out.push_str(&format!("{ms}\t{}\t{:.4}\t{}\t{}\n", person.name, r.avg, lv.tick, bars.join("\t")));
        }
    }
    if let Ok(mut f) = file.lock() {
        let _ = f.write_all(out.as_bytes());
    }
}

fn h2(ui: &mut Ui, p: &Pal, text: &str) {
    let r = widgets::text(ui, theme::para(ui, text, theme::sans(18.4), p.ink, -0.09, f32::INFINITY, 1.6));
    boxes::mark("h2", r.rect);
    ui.add_space(10.0);
}

/// .occ: a quiet explanation.
fn occ(ui: &mut Ui, p: &Pal, s: &Sz, text: &str) {
    let r = widgets::text(ui, theme::para(ui, text, theme::sans(s.small), p.muted, 0.0, ui.available_width(), 1.6));
    boxes::mark(".occ", r.rect);
    ui.add_space(16.0);
}

/// .msg: what a form answers, quiet or as a warning.
fn msg(ui: &mut Ui, p: &Pal, s: &Sz, text: &str, err: bool) {
    if text.is_empty() {
        return;
    }
    ui.add_space(12.0);
    let r = widgets::text(ui, theme::para(ui, text, theme::sans(s.small), if err { p.warn } else { p.muted }, 0.0, ui.available_width(), 1.6));
    boxes::mark(".msg", r.rect);
}

/// What the page has under a link that is an inline block ("Copy link to this room"): it stands on a
/// line of the card's own text size, which reaches a little further down than the smaller link.
/// A small heading inside a card (the address book's parts), in the switches' letters.
fn caption(ui: &mut Ui, p: &Pal, s: &Sz, text: &str) {
    widgets::text(ui, theme::para(ui, text, theme::mono(s.small), p.ink2, 0.04 * s.small, ui.available_width(), 1.6));
    ui.add_space(4.0);
}

/// A row of the address book: the name (and a quiet word after it), small buttons at the right. Which
/// button was clicked.
fn name_row(ui: &mut Ui, p: &Pal, s: &Sz, name: &str, note: &str, buttons: &[(&str, bool)]) -> Option<usize> {
    let mut hit = None;
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 34.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        for (i, (label, warn)) in buttons.iter().enumerate().rev() {
            if widgets::small_ctl(ui, p, s, label, *warn).clicked() {
                hit = Some(i);
            }
            ui.add_space(6.0);
        }
        let w = ui.available_width().max(40.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
        let name_g = widgets::clipped(ui, name, theme::sans(s.body), p.ink, 0.0, w);
        let after = r.min.x + name_g.size().x;
        let y = r.center().y - name_g.size().y / 2.0;
        ui.painter().galley(pos2(r.min.x, y), name_g, p.ink);
        if !note.is_empty() {
            let note_g = widgets::clipped(ui, &format!("· {note}"), theme::sans(s.small), p.muted, 0.0, (r.max.x - after - 8.0).max(0.0));
            ui.painter().galley(pos2(after + 8.0, r.center().y - note_g.size().y / 2.0), note_g, p.muted);
        }
    });
    hit
}

fn under_inline(s: &Sz) -> f32 {
    0.531 * (s.body - s.small)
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
            if widgets::account_pill(ui, p, s, "Back to the room", false, 0, ui.ctx().screen_rect().width() * 0.6).clicked() {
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
        // open contact requests: a number on the name (0.6.3). A request that came in through the join stream
        // marks the book stale; it is read again at once, not with the next 10 s round
        if logged && st.book_stale && !self.book_asked {
            self.book_asked = true;
            self.send(Cmd::BookLoad);
        } else if !st.book_stale {
            self.book_asked = false;
        }
        let asked = if logged && st.book_loaded { st.book.incoming.len() } else { 0 };
        let resp = widgets::account_pill(ui, p, s, &label, logged, asked, ui.ctx().screen_rect().width() * 0.46);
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
            // the owner's name and password live on the owner page; an individual login has its own room;
            // both have the address book (with how many asked to be a contact)
            let asked = st.book.incoming.len();
            let book = if asked > 0 { format!("Contacts · {asked} new") } else { "Contacts".to_string() };
            let items: Vec<(&str, u8, bool)> = if owner {
                vec![("Owner dashboard", 0, false), (book.as_str(), 4, false), ("Log out", 3, true)]
            } else {
                vec![("Your private room", 1, false), (book.as_str(), 4, false), ("Name and password", 2, false), ("Log out", 3, true)]
            };
            let width = items.iter().map(|i| theme::line(ui, i.0, theme::mono(s.small), p.ink2, 0.0).size().x + 1.6 * s.small).fold(128.0_f32, f32::max);
            let mut pick = None;
            let shown = egui::Area::new(egui::Id::new("acct-menu"))
                .order(egui::Order::Foreground)
                .pivot(egui::Align2::RIGHT_TOP)
                .fixed_pos(resp.rect.right_bottom() + vec2(0.0, 6.0))
                .show(ui.ctx(), |ui| {
                    let under = ui.painter().add(egui::Shape::Noop);
                    let menu = egui::Frame::new()
                        .fill(p.surface)
                        .stroke(Stroke::new(1.0_f32, p.line))
                        .corner_radius(8)
                        .inner_margin(egui::Margin::same(6))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = Vec2::ZERO;
                            ui.set_width(width);
                            for (label, id, warn) in &items {
                                if widgets::menu_item(ui, p, s, label, *warn).clicked() {
                                    pick = Some(*id);
                                }
                            }
                        });
                    // the menu's shadow may fall beyond the area's own bounds
                    ui.painter().with_clip_rect(Rect::EVERYTHING).set(under, crate::shadow::card(ui.ctx(), menu.response.rect, 8.0));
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
                Some(4) => {
                    self.open(Card::Contacts);
                    self.remove_ask = None;
                    self.send(Cmd::BookLoad);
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
        boxes::mark(".mark", logo);
        ui.painter().add(Shadow { offset: [0, 0], blur: 14, spread: 0, color: alpha(p.seal, 0.16) }.as_shape(logo.shrink(12.0), CornerRadius::same(40)));
        // in the room the ring talks with whoever is talking; outside it is the drawn logo
        widgets::logo(ui, logo, p.seal, live);
        let sub = theme::line(ui, "PRIVATE · PASSWORD PROTECTED", theme::mono(s.small), p.seal, 0.2 * s.small);
        let title = theme::line(ui, "Voice Room", theme::sans(30.4), p.ink, -0.304);
        let x = rect.min.x + 58.0 + 16.0;
        let block = s.small * 1.3 + 4.0 + 30.4 * 1.04;
        let top = rect.center().y - block / 2.0;
        boxes::mark(".sub", Rect::from_min_size(pos2(x, top), vec2(rect.max.x - x, s.small * 1.3)));
        boxes::mark("h1", Rect::from_min_size(pos2(x, top + s.small * 1.3 + 4.0), vec2(rect.max.x - x, 30.4 * 1.04)));
        ui.painter().galley(pos2(x, widgets::mid(ui.ctx(), top + s.small * 1.3 / 2.0, s.small * 1.3, &sub)), sub, p.seal);
        let ty = widgets::mid(ui.ctx(), top + s.small * 1.3 + 4.0 + 30.4 * 1.04 / 2.0, 30.4 * 1.04, &title);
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
        widgets::card_named(ui, p, s, "#join", |ui| {
            h2(ui, p, if logged.is_some() { "Individual login" } else { "General login" });
            if let Some(l) = &logged {
                let name = if l.name.is_empty() { "yourself" } else { l.name.as_str() };
                let parts = [("Joining as ", theme::sans(s.body), p.ink2, false), (name, theme::sans_bold(s.body), p.ink, false)];
                widgets::text(ui, theme::rich(ui, &parts, ui.available_width(), 1.6));
                ui.add_space(16.0);
            }
            if st.rooms.len() > 1 {
                let r = widgets::text(ui, theme::para(ui, "Room", theme::sans(s.small), p.ink2, 0.0, f32::INFINITY, 1.6));
                boxes::mark("#roomLbl", r.rect);
                ui.add_space(5.6);
                self.room_select(ui, p, s, st);
                if let Some(note) = self.room(st).map(room_note).filter(|n| !n.is_empty()) {
                    ui.add_space(8.0);
                    let r = widgets::text(ui, theme::para(ui, note, theme::sans(s.small), p.muted, 0.0, ui.available_width(), 1.6));
                    boxes::mark("#roomNote", r.rect);
                }
                if let Some((link, name)) = self.room(st).map(|r| (r.link.clone(), r.name.clone())).filter(|(l, _)| !l.is_empty()) {
                    ui.add_space(8.8);
                    self.copy_link(ui, p, s, &link, &name, false);
                    ui.add_space(under_inline(s));
                }
                ui.add_space(17.6);
            }
            if logged.is_none() {
                let before = self.name.clone();
                let name = widgets::field(ui, p, s, "Your name", &mut self.name, false, 32);
                if let Some(token) = room_token(&self.name, &self.site) {
                    // a room link pasted where the name goes: open that room, keep the name
                    self.name = if room_token(&before, &self.site).is_some() { self.settings.name.clone() } else { before };
                    self.send(Cmd::RoomLink(token));
                }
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
            // the update (0.6.6, update.rs), as on Android: "… is available." and its button. This card is not
            // shown in a room, and the session looks only outside one
            if !st.update_msg.is_empty() {
                ui.add_space(10.0);
                msg(ui, p, s, &st.update_msg, st.update_err);
                if st.update.is_some() && !st.update_busy {
                    ui.add_space(6.0);
                    let auto = self.hooks.auto_update && !std::mem::replace(&mut self.update_sent, true);
                    if widgets::small_ctl(ui, p, s, "Update", false).clicked() || auto {
                        self.send(Cmd::Update);
                    }
                }
            }
            // where the page says "Get the app: Android · Windows": which app this is
            ui.add_space(14.0);
            let g = theme::line(ui, &format!("native rust build {VERSION}"), theme::mono(s.small), p.muted, 0.04 * s.small);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), s.small * 1.6), Sense::hover());
            boxes::mark(".getapp", rect);
            ui.painter().galley(pos2(rect.center().x - g.size().x / 2.0, widgets::mid16(ui.ctx(), rect.center().y, &g)), g, p.muted);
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
            let (resp, origin) = widgets::text_click(ui, g.clone());
            boxes::mark(".occ", resp.rect);
            let on_mail = |at: Pos2| {
                let i = g.cursor_from_pos(at - origin).ccursor.index;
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
            } else if let Some(token) = room_token(&user, &self.site) {
                self.local_msg = None;
                self.login_name.clear();
                self.send(Cmd::RoomLink(token));
                self.open(Card::Join);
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
            // calls to this login on this computer: here, where the account is changed (CALLS.md)
            self.calls_switch(ui, p, s, st);
            ui.add_space(16.0);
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
        widgets::card_named(ui, p, s, ".notify-card", |ui| {
            let label = theme::line(ui, "Tell me when someone joins", theme::mono(s.small), p.ink2, 0.04 * s.small);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(label.size().x, 26.0), Sense::hover());
                boxes::mark(".notify-card .qlabel", Rect::from_center_size(r.center(), vec2(label.size().x, s.small * 1.6)));
                ui.painter().galley(pos2(r.min.x, widgets::mid16(ui.ctx(), r.center().y, &label)), label, p.ink2);
                ui.add_space((ui.available_width() - 46.0).max(12.0));
                if widgets::switch(ui, p, st.notify, true).clicked() {
                    self.send(Cmd::Notify(!st.notify));
                }
            });
            // no status line (owner, 2026-11-09), only why "on" does nothing yet
            if st.notify && !st.joined_once && st.login.is_none() {
                ui.add_space(8.0);
                widgets::text(ui, theme::para(ui, "It starts once you have joined the room on this computer.", theme::mono(s.small), p.muted, 0.0, ui.available_width(), 1.6));
            }
        });
    }

    /// "Calls ring on this computer" (CALLS.md): where the account is changed, as the owner wants it (owner
    /// 2026-11-24: «Locate it where indi accounts have their settings of profile management», «I said the switch
    /// should be only on the page where account is modified»): an individual login's "Name and password", the
    /// owner's dashboard.
    fn calls_switch(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, st: &State) {
        let label = theme::line(ui, "Calls ring on this computer", theme::mono(s.small), p.ink2, 0.04 * s.small);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(label.size().x, 26.0), Sense::hover());
            boxes::mark("#callsRow", r);
            ui.painter().galley(pos2(r.min.x, widgets::mid16(ui.ctx(), r.center().y, &label)), label, p.ink2);
            ui.add_space((ui.available_width() - 46.0).max(12.0));
            if widgets::switch(ui, p, st.calls, true).clicked() {
                self.send(Cmd::Calls(!st.calls));
            }
        });
    }

    /// A call that rings for you (CALLS.md): who calls, into which room, Answer and Decline; an encrypted
    /// room's password first. In a room, answering leaves it.
    fn ring_card(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, st: &State) {
        let Some(r) = st.ring.clone() else { return };
        if self.ring_seen != r.call.id {
            self.ring_seen = r.call.id.clone();
            self.ring_pw.clear();
            self.local_msg = None;
        }
        let in_room = matches!(st.phase, Phase::Connected | Phase::Reconnecting);
        let busy = st.phase == Phase::Joining;
        let (mut answer, mut decline) = (false, false);
        widgets::card_named(ui, p, s, "#ring", |ui| {
            h2(ui, p, "Incoming call");
            let parts = [
                (r.call.from.as_str(), theme::sans_bold(s.body), p.ink, false),
                (" is calling you into ", theme::sans(s.body), p.ink2, false),
                (r.call.room.as_str(), theme::sans_bold(s.body), p.ink, false),
            ];
            widgets::text(ui, theme::rich(ui, &parts, ui.available_width(), 1.6));
            if in_room && !st.room_name.is_empty() {
                occ(ui, p, s, &format!("Answering leaves {}.", st.room_name));
            } else {
                ui.add_space(12.0);
            }
            if r.call.e2ee {
                let f = widgets::field(ui, p, s, "Room password", &mut self.ring_pw, true, 4096);
                answer |= enter(&f, ui);
                occ(ui, p, s, ENC_NOTE);
            }
            answer |= widgets::primary(ui, p, Some(icons::mic()), "Answer", !busy).clicked();
            let (text, err) = if busy {
                ("Connecting…".to_string(), false)
            } else {
                self.local_msg.clone().filter(|_| !r.err).unwrap_or((r.msg.clone(), r.err))
            };
            msg(ui, p, s, &text, err);
            decline = widgets::link_block(ui, p, s, "Decline", true).clicked();
        });
        ui.add_space(16.0);
        if answer && !busy {
            if r.call.e2ee && self.ring_pw.is_empty() {
                self.say(RING_PW, true);
            } else {
                self.local_msg = None;
                let pw = std::mem::take(&mut self.ring_pw);
                self.send(Cmd::Answer(pw));
            }
        }
        if decline {
            self.send(Cmd::Decline);
        }
    }

    /// #contacts: the address book (CALLS.md, «Both accept»): who you are connected with, who asked you,
    /// whom you asked, and a request by account name.
    fn contacts_card(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, st: &State) {
        let mut todo: Option<Cmd> = None;
        let (mut add, mut back) = (false, false);
        widgets::card_named(ui, p, s, "#contacts", |ui| {
            h2(ui, p, "Contacts");
            if !st.book.incoming.is_empty() {
                caption(ui, p, s, "Asked to be your contact");
                for c in &st.book.incoming {
                    match name_row(ui, p, s, &c.name, "", &[("Accept", false), ("Decline", true)]) {
                        Some(0) => todo = Some(Cmd::Contact { op: "accept", value: c.id.clone() }),
                        Some(_) => todo = Some(Cmd::Contact { op: "decline", value: c.id.clone() }),
                        None => {}
                    }
                }
                ui.add_space(14.0);
                caption(ui, p, s, "Your contacts");
            }
            if st.book.contacts.is_empty() {
                if st.book_loaded {
                    occ(ui, p, s, NO_CONTACTS);
                }
            } else {
                for c in &st.book.contacts {
                    let asking = self.remove_ask.as_ref().map(|(id, _)| id == &c.id).unwrap_or(false);
                    if asking {
                        // what a browser would ask in a dialog stands in the row
                        match name_row(ui, p, s, &format!("Remove {}?", c.name), "", &[("Remove", true), ("Cancel", false)]) {
                            Some(0) => {
                                todo = Some(Cmd::Contact { op: "remove", value: c.id.clone() });
                                self.remove_ask = None;
                            }
                            Some(_) => self.remove_ask = None,
                            None => {}
                        }
                    } else if !c.pair {
                        // the owner's book: an account he sees without a pair, nothing to remove
                        name_row(ui, p, s, &c.name, "", &[]);
                    } else if name_row(ui, p, s, &c.name, "", &[("Remove", false)]).is_some() {
                        self.remove_ask = Some((c.id.clone(), c.name.clone()));
                    }
                }
            }
            if !st.book.outgoing.is_empty() {
                ui.add_space(14.0);
                caption(ui, p, s, "Waiting for");
                for (rid, name) in &st.book.outgoing {
                    if name_row(ui, p, s, name, "", &[("Cancel", false)]).is_some() {
                        todo = Some(Cmd::Contact { op: "cancel", value: rid.clone() });
                    }
                }
            }
            ui.add_space(18.0);
            let f = widgets::field(ui, p, s, "Add someone by their account name", &mut self.book_add, false, 32);
            if std::mem::take(&mut self.focus) {
                f.request_focus();
            }
            add = widgets::primary(ui, p, None, "Send request", !st.busy).clicked() || enter(&f, ui);
            let (text, err) = self.card_msg(st);
            msg(ui, p, s, &text, err);
            back = widgets::link_block(ui, p, s, "Back", false).clicked();
        });
        if add {
            let name = self.book_add.trim().to_string();
            if name.is_empty() || name.chars().count() > 32 {
                self.say(BAD_NAME, true);
            } else {
                todo = Some(Cmd::Contact { op: "add", value: name });
                self.book_add.clear();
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

    /// In the room (CALLS.md): "Call someone into this room", the contacts to tick, and a line for each
    /// call placed (Ringing…, Answered, Declined, No answer), with Hang up while any rings.
    fn call_section(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, st: &State) {
        if st.login.is_none() {
            return;
        }
        ui.add_space(14.0);
        if !self.call_pick && st.placed.is_empty() {
            if widgets::link(ui, p, s, "Call someone into this room").clicked() {
                self.call_pick = true;
                self.picked.clear();
                self.send(Cmd::BookLoad);
            }
            if !st.placed_msg.is_empty() {
                msg(ui, p, s, &st.placed_msg, st.placed_err);
            }
            return;
        }
        if self.call_pick {
            caption(ui, p, s, "Call into this room");
            // a contact in the room already answers to their account name here (names are unique)
            let here: HashSet<String> = st.people.iter().map(|x| x.name.to_lowercase()).collect();
            if st.book.contacts.is_empty() {
                occ(ui, p, s, if st.book_loaded { NO_CONTACTS_ROOM } else { "…" });
            }
            for c in &st.book.contacts {
                if here.contains(&c.name.to_lowercase()) {
                    name_row(ui, p, s, &c.name, "here", &[]);
                    continue;
                }
                let mut on = self.picked.contains(&c.id);
                widgets::checkbox(ui, p, s, &c.name, &mut on);
                if on {
                    self.picked.insert(c.id.clone());
                } else {
                    self.picked.remove(&c.id);
                }
            }
            ui.add_space(8.0);
            let mut close = false;
            ui.horizontal(|ui| {
                let ids: Vec<String> = st.book.contacts.iter().filter(|c| self.picked.contains(&c.id)).map(|c| c.id.clone()).collect();
                if widgets::small_ctl(ui, p, s, if ids.len() > 1 { "Call them" } else { "Call" }, false).clicked() && !ids.is_empty() {
                    self.send(Cmd::Ring(ids));
                    close = true;
                }
                ui.add_space(8.0);
                if widgets::small_ctl(ui, p, s, "Cancel", false).clicked() {
                    close = true;
                }
            });
            if close {
                self.call_pick = false;
                self.picked.clear();
            }
        }
        // a callee shows only while it rings and once joined (owner 2026-11-24: «The account called is only visible
        // while calling and if joined, not after call didnt come trhough»; session.rs keep_placed drops the rest)
        if !st.placed.is_empty() {
            ui.add_space(10.0);
            for c in &st.placed {
                let word = match c.state.as_str() {
                    "ringing" => "Ringing…",
                    "answering" => "Answering…",
                    _ => "Joined",
                };
                let name = if c.name.is_empty() { st.book.contacts.iter().find(|x| x.id == c.to).map(|x| x.name.as_str()).unwrap_or("Someone") } else { c.name.as_str() };
                name_row(ui, p, s, name, word, &[]);
            }
            if st.placed.iter().any(|c| matches!(c.state.as_str(), "ringing" | "answering")) {
                ui.add_space(6.0);
                if widgets::small_ctl(ui, p, s, "Hang up", true).clicked() {
                    self.send(Cmd::HangUp);
                }
            }
        }
        if !st.placed_msg.is_empty() {
            msg(ui, p, s, &st.placed_msg, st.placed_err);
        }
    }

    /// "Copy link to this room": the link goes to the clipboard and the card's message line says so, as
    /// the page's does (under the Join button, or in the room).
    fn copy_link(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, link: &str, room: &str, in_room: bool) {
        if widgets::link(ui, p, s, "Copy link to this room").clicked() {
            ui.ctx().copy_text(link.to_string());
            let said = format!("Link to {room} copied.");
            self.name_missing = false; // the line's newest word wins
            self.send(if in_room { Cmd::RoomNote(said) } else { Cmd::JoinNote(said) });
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
        let h = (name_h + meta_h + if under { 5.0 + bsize.y } else { 0.0 } + s.body + 2.0).max(52.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
        boxes::mark("#roomBtn", rect);
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        let popup = ui.id().with("rooms");
        let open = ui.memory(|m| m.is_popup_open(popup)) || (self.hooks.open == "rooms" && st.phase == Phase::Idle);
        if open {
            ui.painter().rect_stroke(rect, 10, Stroke::new(3.0_f32, alpha(p.seal, 0.18)), StrokeKind::Outside);
        }
        ui.painter().rect_filled(rect, 10, p.surface2);
        if !open {
            ui.painter().add(crate::shadow::well(ui.ctx(), rect, 10.0)); // open, the ring takes its place
        }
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
            widgets::list_shadow(ui, popup);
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
            self.send(Cmd::KeepRoom(id.clone()));
            self.room_id = id;
            self.send(Cmd::ClearJoinMsg);
            self.password.clear();
            ui.memory_mut(|m| m.close_popup());
        }
    }

    /// The question before someone is removed, in a card over the dimmed window that takes every click until
    /// it is answered. Some(true): Remove; Some(false): Cancel, Escape or a click beside the card; None: it waits.
    fn kick_dialog(&self, ctx: &egui::Context, p: &Pal, s: &Sz, identity: &str, name: &str) -> Option<bool> {
        let w = (ctx.screen_rect().width() - 2.0 * 24.0 - 2.0 * 22.0).clamp(200.0, 340.0);
        let frame = egui::Frame::new()
            .fill(p.surface)
            .stroke(Stroke::new(1.0_f32, p.line))
            .corner_radius(14)
            .inner_margin(egui::Margin::same(22))
            .shadow(Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(110) });
        let mut answer = None;
        let shown = egui::Modal::new(egui::Id::new(("kick-ask", identity)))
            .frame(frame)
            .backdrop_color(Color32::from_black_alpha(150))
            .show(ctx, |ui| {
                ui.set_width(w);
                widgets::text(ui, theme::para(ui, &format!("Remove {name} from the room?"), theme::sans(s.body), p.ink, 0.0, w, 1.5));
                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    let yes = widgets::small_ctl(ui, p, s, "Remove", true);
                    boxes::mark("kick:confirm", yes.rect);
                    if yes.clicked() {
                        answer = Some(true);
                    }
                    ui.add_space(8.0);
                    let no = widgets::small_ctl(ui, p, s, "Cancel", false);
                    boxes::mark("kick:cancel", no.rect);
                    if no.clicked() {
                        answer = Some(false);
                    }
                });
            });
        if answer.is_none() && shown.should_close() {
            answer = Some(false);
        }
        answer
    }

    /// #room: who is here, your options, Mute and Leave; for a moderator the small buttons on each row.
    fn room_card(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, st: &State) {
        widgets::card_named(ui, p, s, "#room", |ui| {
            // .roomhead
            let ok = st.phase == Phase::Connected;
            let status = theme::line(ui, if ok { "CONNECTED" } else { "RECONNECTING…" }, theme::mono(s.small), p.ink2, 0.08 * s.small);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), s.small * 1.6), Sense::hover());
            boxes::mark(".roomhead", rect);
            let dot = pos2(rect.min.x + 3.5, rect.center().y);
            let c = if ok { p.verify } else { p.seal };
            ui.painter().circle_filled(dot, 6.5, alpha(c, 0.2));
            ui.painter().circle_filled(dot, 3.5, c);
            let sx = rect.min.x + 7.0 + 0.7 * s.small;
            let after = sx + status.size().x;
            ui.painter().galley(pos2(sx, widgets::mid16(ui.ctx(), rect.center().y, &status)), status, p.ink2);
            let title = widgets::clipped(ui, &st.room_name.to_uppercase(), theme::mono(s.small), p.ink, 0.08 * s.small, (rect.max.x - after - 12.0).max(40.0));
            ui.painter().galley(pos2(rect.max.x - title.size().x, widgets::mid16(ui.ctx(), rect.center().y, &title)), title, p.ink);
            ui.add_space(14.0);
            if st.e2ee {
                ui.add_space(-4.0);
                let note = "End-to-end encrypted: only people with this room's password can hear it.";
                let g = theme::para(ui, note, theme::sans(s.small), p.verify, 0.0, ui.available_width() - 0.85 * s.small - 0.5 * s.small, 1.6);
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), widgets::text_height(&g)), Sense::hover());
                boxes::mark(".e2ee", r);
                let side = 0.85 * s.small;
                widgets::icon(ui, icons::lock(), Rect::from_min_size(pos2(r.min.x, r.min.y + (s.small * 1.6 - side) / 2.0), Vec2::splat(side)), p.verify);
                widgets::paint_text(ui.painter(), pos2(r.min.x + side + 0.5 * s.small, r.min.y), g);
                ui.add_space(14.0);
            }
            if !st.room_link.is_empty() {
                // the page's link is an inline block on a line of the card's own text size: that line's
                // height, not the link's margin of -4 px, decides how far below the head it sits
                ui.add_space(1.05 * (s.body - s.small));
                self.copy_link(ui, p, s, &st.room_link, &st.room_name, true);
                ui.add_space(14.0);
            }
            self.options(ui, p, s, st);
            ui.add_space(12.0);
            let mut act: Option<(RowClick, usize)> = None;
            for (i, person) in st.people.iter().enumerate() {
                if i > 0 {
                    ui.add_space(8.0);
                }
                let ring = self.rings.get(&person.identity);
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
                    lvl: ring.map(|r| &r.lvl),
                    avg: ring.map(|r| r.avg).unwrap_or(0.0),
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
            // "Remove <name> from the room?" in a dialog over the dimmed window, as the page (the browser's own) and
            // the Android app ask it. Until 0.6.6 it was a line under the list, and on the owner's laptop it went
            // unanswered: no removal ever reached the site (owner 2026-11-25: «remove button for owner account
            // doesnt work for users. owner has to be able to kick out users»).
            if let Some((identity, name)) = self.kick_ask.clone() {
                if st.people.iter().any(|x| x.identity == identity) {
                    match self.kick_dialog(ui.ctx(), p, s, &identity, &name) {
                        Some(true) => {
                            log::info!("owner tools: removing someone from the room");
                            self.send(Cmd::Moderate { action: "kick", identity });
                            self.kick_ask = None;
                        }
                        Some(false) => self.kick_ask = None,
                        None => {}
                    }
                } else {
                    self.kick_ask = None; // they left meanwhile
                }
            }
            self.call_section(ui, p, s, st);
            ui.add_space(16.0);
            // .controls
            let w = (ui.available_width() - 10.0) / 2.0;
            ui.horizontal(|ui| {
                let (icon, label, kind) = if st.muted { (icons::mic_off(), "Unmute", Ctl::Off) } else { (icons::mic(), "Mute", Ctl::Plain) };
                // #muteBtn, with the page's title: what the keys do (keys(), below)
                let mute = widgets::ctl(ui, p, Some(icon), label, kind, w);
                if widgets::hint(mute, p, s, "M mutes and unmutes. Muted, hold the space bar to talk.").clicked() {
                    self.send(Cmd::MuteFlip);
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
            // #micRetry: in the room without a microphone, one click looks for it again (no rejoin)
            if st.mic_retry {
                ui.add_space(10.0);
                let r = widgets::small_ctl(ui, p, s, "Enable microphone", false);
                boxes::mark("#micRetry", r.rect);
                if r.clicked() {
                    self.send(Cmd::MicRetry);
                }
            }
        });
    }

    /// .opts: your options, folded above the people.
    fn options(&mut self, ui: &mut Ui, p: &Pal, s: &Sz, st: &State) {
        let open = self.settings.options_open || self.hooks.open == "options" || self.hooks.open == "mic" || self.hooks.open == "out";
        // its two lines, 0.5em of the card's text above and below, the border (3.25rem at least)
        let h = (16.0 * 1.3 + 1.0 + s.small * 1.3 + s.body + 2.0).max(52.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
        boxes::mark(".opts-btn", rect);
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        let round = if open { CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 } } else { CornerRadius::same(10) };
        if open {
            ui.painter().rect_stroke(rect, round, Stroke::new(3.0_f32, alpha(p.seal, 0.18)), StrokeKind::Outside);
        }
        ui.painter().rect_filled(rect, round, p.surface2);
        if !open {
            ui.painter().add(crate::shadow::well(ui.ctx(), rect, 10.0)); // open, the ring takes its place
        }
        ui.painter().rect_stroke(rect, round, Stroke::new(1.0_f32, if open { p.seal } else if resp.hovered() { p.muted } else { p.control }), StrokeKind::Inside);
        widgets::icon(ui, icons::options(), Rect::from_center_size(pos2(rect.min.x + 16.0 + 10.0, rect.center().y), vec2(20.0, 20.0)), p.seal);
        let quality = self.settings.quality.min(2);
        let ns = self.settings.ns.min(2);
        // folded, its line shows your settings, e.g. "48 kbit/s · Strong · 50%" (the rate in force: the
        // quality's lower one while the connection is weak)
        let sending = if st.weak { st.sending } else { BITRATES[quality] };
        let summary = format!("{} kbit/s · {} · {}%", sending / 1000, ["Off", "Standard", "Strong"][ns], self.settings.volume);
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
            // 2 px above its first row; one of them is the frame's own line, which the page's body does not have at its top
            .inner_margin(egui::Margin { left: 16, right: 16, top: 1, bottom: 16 })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let label = |ui: &mut Ui, t: &str| theme::line(ui, t, theme::mono(s.small), p.ink2, 0.04 * s.small);
                let note = |ui: &mut Ui, t: &str, color: Color32| {
                    ui.add_space(8.0);
                    let r = widgets::text(ui, theme::para(ui, t, theme::mono(s.small), color, 0.0, ui.available_width(), 1.6));
                    boxes::mark(".qinfo", r.rect);
                };
                // your microphone
                if !st.mics.is_empty() {
                    ui.add_space(14.0);
                    let g = theme::para(ui, "Your microphone", theme::mono(s.small), p.ink2, 0.04 * s.small, f32::INFINITY, 1.6);
                    let r = widgets::text(ui, g);
                    boxes::mark(".qlabel", r.rect);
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
                // your loudspeaker: where you hear the others (the page's #outRow: only with two or more to
                // choose from). Its first entry is the system's own choice, which follows the system.
                if st.outs.len() >= 2 {
                    ui.add_space(14.0);
                    let g = theme::para(ui, "Your loudspeaker", theme::mono(s.small), p.ink2, 0.04 * s.small, f32::INFINITY, 1.6);
                    let r = widgets::text(ui, g);
                    boxes::mark(".qlabel", r.rect);
                    ui.add_space(8.0);
                    let names: Vec<String> = std::iter::once("Default".to_string()).chain(st.outs.iter().map(|o| o.1.clone())).collect();
                    let chosen = st.out.as_ref().and_then(|id| st.outs.iter().position(|o| &o.0 == id)).map_or(0, |i| i + 1);
                    if let Some(i) = widgets::picker(ui, p, s, "out", &names, chosen, self.hooks.open == "out") {
                        let id = i.checked_sub(1).map(|i| st.outs[i].0.clone());
                        self.settings.out = id.clone();
                        self.settings.save();
                        self.send(Cmd::Out(id));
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
                // it counts at once; while the connection is weak, the page's words for the lower rate
                let kbit = format!("{} kbit/s", BITRATES[self.settings.quality.min(2)] / 1000);
                if st.weak {
                    note(ui, &format!("{} kbit/s for now: your connection is weak ({kbit} when it recovers)", st.sending / 1000), Color32::from_rgb(0xd9, 0xa4, 0x41));
                } else {
                    note(ui, &kbit, p.muted);
                }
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
                ][self.settings.ns.min(2)], p.muted);
                // how loud the others are: a slider between its label and the number
                ui.add_space(14.0);
                let g = label(ui, "Volume");
                let num = theme::line(ui, &format!("{}%", self.settings.volume), theme::mono(s.small), p.ink2, 0.0);
                let num_w = theme::line(ui, "100%", theme::mono(s.small), p.ink2, 0.0).size().x.max(4.5 * 0.5 * s.small);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(g.size().x, 26.0), Sense::hover());
                    // the page's label carries a margin below itself: its line stands at the row's top
                    let line = Rect::from_min_size(r.min, vec2(g.size().x, s.small * 1.6));
                    boxes::mark(".qlabel", line);
                    ui.painter().galley(pos2(line.min.x, widgets::mid16(ui.ctx(), line.center().y, &g)), g, Color32::WHITE);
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
                    boxes::mark(".vnum", Rect::from_center_size(r.center(), vec2(num_w, s.small * 1.6)));
                    ui.painter().galley(pos2(r.max.x - num.size().x, widgets::mid16(ui.ctx(), r.center().y, &num)), num, p.ink2);
                });
            });
        boxes::mark(".opts-body", body.response.rect);
        // The page's body has no border at its top: the one line between head and body is the head's own
        // lower border. So the body frame's upper line is painted over, and only that.
        let ppp = ui.ctx().pixels_per_point();
        let y = (rect.max.y * ppp).round() / ppp;
        let seam = Rect::from_min_max(pos2(body.response.rect.min.x + 1.0, y), pos2(body.response.rect.max.x - 1.0, y + 1.0));
        ui.painter().with_clip_rect(seam).rect_filled(seam.expand(2.0), 0, p.surface2);
    }

    /// Bench screenshots: log in and join by itself, open a card, take a picture of the window, leave.
    fn test_aids(&mut self, ctx: &egui::Context, st: &State) {
        if boxes::every() {
            boxes::write();
        }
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
                "contacts" => {
                    self.open(Card::Contacts);
                    self.send(Cmd::BookLoad);
                }
                _ => {}
            }
        }
        // calls on the bench (CALLS.md): a ring answered by itself; in a room, contacts called by name
        if self.hooks.auto_answer {
            if let Some(r) = st.ring.as_ref().filter(|r| r.call.id != self.auto_answered && !r.answering) {
                self.auto_answered = r.call.id.clone();
                log::info!("test: answering the call by itself");
                self.send(Cmd::Answer(String::new()));
            }
        }
        let in_room = matches!(st.phase, Phase::Connected);
        if !self.hooks.auto_call.is_empty() && in_room && !self.auto_called && st.book_loaded {
            self.auto_called = true;
            let ids: Vec<String> = st.book.contacts.iter().filter(|c| self.hooks.auto_call.iter().any(|n| n.eq_ignore_ascii_case(&c.name))).map(|c| c.id.clone()).collect();
            log::info!("test: calling {} contact(s) by themselves", ids.len());
            self.send(Cmd::Ring(ids));
        }
        if self.hooks.open == "call" && in_room && !self.call_pick && st.placed.is_empty() && !self.auto_called {
            self.auto_called = true;
            self.call_pick = true;
            self.send(Cmd::BookLoad);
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
            boxes::write();
            log::info!("screenshot {}x{} to {}: {:?}", w, h, path.display(), saved.map(|r| r.is_ok()));
            self.send(Cmd::Leave);
            self.quitting = true; // really end, not into the notification area
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// A label with its segmented control: on one line when both fit (label left, control right), else the
/// control under the label, as the page's flex row wraps.
fn label_and_segments(ui: &mut Ui, p: &Pal, s: &Sz, label: std::sync::Arc<egui::Galley>, names: &[&str], selected: usize, enabled: &[bool]) -> Option<usize> {
    let pad_x = 0.95 * s.small;
    let seg_w: f32 = names.iter().map(|n| theme::line(ui, n, theme::mono(s.small), p.ink2, 0.04 * s.small).size().x + 0.04 * s.small + 2.0 * pad_x).sum::<f32>() + 8.0;
    if label.size().x + 12.0 + seg_w <= ui.available_width() {
        let mut out = None;
        ui.horizontal(|ui| {
            let h = s.small * 1.6 + 0.8 * s.small + 8.0;
            let (r, _) = ui.allocate_exact_size(vec2(label.size().x, h), Sense::hover());
            boxes::mark(".qlabel", Rect::from_center_size(r.center(), vec2(label.size().x, s.small * 1.6)));
            ui.painter().galley(pos2(r.min.x, widgets::mid16(ui.ctx(), r.center().y, &label)), label, Color32::WHITE);
            ui.add_space(ui.available_width() - seg_w);
            out = widgets::segmented(ui, p, s, names, selected, enabled);
        });
        out
    } else {
        let r = widgets::text(ui, label);
        boxes::mark(".qlabel", r.rect);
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
    boxes::mark(".credit", rect);
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let mut x = rect.center().x - total / 2.0;
    ui.painter().galley(pos2(x, widgets::mid16(ui.ctx(), rect.center().y, &by)), by.clone(), p.muted);
    x += by.size().x + 0.6 * 12.48;
    widgets::icon(ui, icons::entrosana(), Rect::from_min_size(pos2(x, rect.min.y), Vec2::splat(logo)), p.seal);
    x += logo + 0.34 * 16.8;
    let color = if resp.hovered() { p.seal } else { p.ink2 };
    let name = theme::line(ui, "entrosana", theme::mono(16.8), color, 0.0);
    ui.painter().galley(pos2(x, widgets::mid16(ui.ctx(), rect.center().y, &name)), name, color);
    if resp.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab("https://entrosana.com"));
    }
    ui.add_space(10.0);
    let g = theme::line(ui, "Security and data", theme::mono(12.48), p.muted, 0.06 * 12.48);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 12.48 * 1.6), Sense::click());
    boxes::mark(".seclink", r);
    let link = Rect::from_center_size(r.center(), g.size());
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


/// The screen's work area (without the taskbar) in points: Windows' own (the primary screen, where the window opens);
/// elsewhere the monitor the window is on.
fn work_area(ctx: &egui::Context) -> Option<Rect> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWORKAREA};
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut r as *mut RECT as *mut _, 0) != 0 && r.bottom > r.top {
            let ppp = ctx.input(|i| i.viewport().native_pixels_per_point).unwrap_or(1.0);
            return Some(Rect::from_min_max(pos2(r.left as f32 / ppp, r.top as f32 / ppp), pos2(r.right as f32 / ppp, r.bottom as f32 / ppp)));
        }
    }
    ctx.input(|i| i.viewport().monitor_size).map(|m| Rect::from_min_size(Pos2::ZERO, m))
}
