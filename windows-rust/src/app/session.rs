//! The room and the account, on a thread of their own. The window sends commands and reads the state;
//! nothing here draws. The join, the key and the encryption settings come from `engine`, shared with
//! the console tool.
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use eframe::egui;
use futures_util::StreamExt;
use livekit::{
    prelude::*,
    webrtc::{
        audio_frame::AudioFrame,
        audio_source::{native::NativeAudioSource, AudioSourceOptions},
        audio_stream::native::NativeAudioStream,
        native::frame_cryptor::EncryptionState,
        stats::RtcStats,
    },
};
use serde_json::{json, Value};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use crate::{api, audio, engine, keys, levels, mic_keys, sound, tray::Tray, watch};

// the page's own texts (site/app.js, object T)
const CHECKING: &str = "Checking…";
const WRONG_PW: &str = "Wrong password.";
const LIMITED: &str = "Too many wrong attempts. Try again in 15 minutes.";
const SERVER: &str = "Something went wrong on the server. Please try again.";
const NETWORK: &str = "No connection to the server.";
const CONNECT_FAIL: &str = "Couldn't connect to the room. Some work or school Wi-Fi blocks the ports it needs; mobile data usually works.";
const NAME_TAKEN: &str = "That name is taken. Choose another one.";
const NAME_LOGIN: &str = "That name belongs to an individual login. Log in with it, or choose another name.";
const NAME_USED: &str = "Someone already uses that name right now. Choose another one.";
const NAME_ROOM: &str = "That name belongs to a room. Choose another one.";
const ROOM_GONE: &str = "That room is closed or no longer exists.";
const MIC_NOT_FOUND: &str = "No microphone found. Plug one in (or switch it on in your system settings), then click Enable microphone.";
const MIC_FAILED: &str = "The microphone could not start. Click Enable microphone to try again.";
const MIC_BACK: &str = "That microphone didn't work, so you're still on the one before.";
const MIC_LOST: &str = "That microphone didn't work. Choose another one.";
const OUT_BACK: &str = "That loudspeaker didn't work, so you're still on the one before.";
const LEFT: &str = "You left the room.";
const REMOVED: &str = "You were removed from the room.";
const LOST: &str = "Connection lost.";
const LOGGED_OUT: &str = "Your individual login no longer works, so you were logged out. Log in again, or use the general login with the room password.";
const BAD_LOGIN: &str = "Wrong name or password.";
const OWNER_PAUSED: &str = "Signing in as owner with the password is paused after too many wrong tries. Use your owner link: it opens it again.";
const WRONG_CURRENT: &str = "Wrong current password.";
const SAVED: &str = "Saved.";
const SAVED_PW: &str = "Saved. On your other devices, log in again with the new password.";
const PRIV_MADE: &str = "Your private room is ready. Send its link and password to whoever you want in it.";
const PRIV_MADE_OPEN: &str = "Your open room is ready. Anyone with its link can join.";
const PRIV_NOW_OPEN: &str = "Your room is open now. Everyone who was in it was disconnected.";
const PRIV_LOCKED: &str = "Your room has a password now and is end-to-end encrypted. Everyone who was in it was disconnected.";
const PRIV_CHANGED: &str = "New password set. Everyone who was in your room was disconnected.";
const PRIV_GONE: &str = "Your private room is deleted.";
const PRIV_LISTED: &str = "Your room is in the room list now: everyone sees it.";
const PRIV_UNLISTED: &str = "Your room is hidden from the room list now: only people with its link find it.";
const BAD_NAME: &str = "Please enter a name (32 characters max).";
const PW_SHORT: &str = "Please enter a password.";
const DID_NOT_WORK: &str = "That didn't work.";
const BAD_LINK: &str = "That personal link doesn't work. Ask the owner for a new one.";
const LINK_USED: &str = "This link was already used to choose a password. Log in with your name and that password.";
const PW_SAVED: &str = "Password saved. You are logged in.";
// contacts and calls (CALLS.md)
const CALL_OVER: &str = "That call is over.";
const CALL_PW: &str = "This room is end-to-end encrypted: enter its password to answer.";
const ROOM_FULL: &str = "That room is full.";
const TO_CALL: &str = "Answering the call…";
const CONTACT_SELF: &str = "That's your own name.";
const CONTACT_FULL: &str = "Too many contacts or open requests.";
const CONTACT_GONE: &str = "That request is gone.";
const CALLS_LIMIT: &str = "Too many calls in the last hour. Try again later.";
const NOT_IN_ROOM: &str = "Calls go out from the room you are in, once you are connected.";

/// "Noise suppression" in Options: nothing, WebRTC's own filter, or RNNoise.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ns {
    Off,
    Standard,
    Strong,
}

impl Ns {
    pub fn from_index(i: usize) -> Ns {
        [Ns::Off, Ns::Standard, Ns::Strong][i.min(2)]
    }

}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Phase {
    #[default]
    Idle,
    Joining,
    Connected,
    Reconnecting,
}

#[derive(Clone, Debug)]
pub struct Person {
    pub identity: String,
    pub name: String,
    pub me: bool,
    pub speaking: bool,
    pub muted: bool,
    /// The owner account: never muted or removed.
    pub protected: bool,
}

/// An individual login (or the owner, whose token is the word "owner" and whose proof is a cookie).
#[derive(Clone, Debug, PartialEq)]
pub struct Login {
    pub token: String,
    pub name: String,
    pub owner: bool,
}

/// An individual login's own private room.
#[derive(Clone, Debug, Default)]
pub struct MyRoom {
    pub link: String,
    pub name: String,
    /// The name its owner gave it ("" = "<name>'s room").
    pub label: String,
    pub open: bool,
    pub listed: bool,
}

/// What the window shows. The session thread writes it, the window reads a copy each frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub rooms: Vec<api::RoomInfo>,
    pub rooms_loaded: bool,
    pub phase: Phase,
    /// Under the Join button: why a join failed, or how the last room ended.
    pub join_msg: String,
    pub join_err: bool,
    pub room_name: String,
    pub room_link: String,
    pub e2ee: bool,
    pub people: Vec<Person>,
    pub muted: bool,
    /// Microphones as (id, name), and the chosen one's id (None = the system's default).
    pub mics: Vec<(String, String)>,
    pub mic: Option<String>,
    /// Loudspeakers the same way: (id, name), and the chosen one's id (None = the system's own). The list
    /// is filled while in a room.
    pub outs: Vec<(String, String)>,
    pub out: Option<String>,
    /// The red line in the room: whose audio can't be decrypted, microphone trouble.
    pub room_msg: String,
    /// The same line in its quiet colour: what the site answered to a mute or a removal, a copied link.
    pub room_info: String,
    /// "Enable microphone" is offered under that line: you are in the room and hear the others, but no
    /// microphone of yours is sent (none found, or it would not start).
    pub mic_retry: bool,
    /// The bitrate the microphone is sent at right now, and whether that is the chosen quality's lower
    /// rate because the media server rates this connection weak (the page's "degraded").
    pub sending: u64,
    pub weak: bool,
    pub login: Option<Login>,
    /// Keep the login on this device ("Remember me").
    pub remember: bool,
    /// "Tell me when someone joins" is on, and whether this computer has joined a room yet
    /// (the proof of that join is what the notifications run on).
    pub notify: bool,
    pub joined_once: bool,
    /// The message of the card that is open (login, account, private room).
    pub card_msg: String,
    pub card_err: bool,
    pub busy: bool,
    pub my_room: Option<MyRoom>,
    /// Counts up whenever the private room was (re)loaded, so the window can refill its fields.
    pub my_room_rev: u32,
    /// May mute and remove here: the owner in any room, an individual login in their own private room.
    pub moderator: bool,
    /// Whom this moderator muted: the only ones they may unmute.
    pub unmutable: Vec<String>,
    /// The window should show another card now (after a login, a logout, a personal link that was checked).
    pub nav: Option<Nav>,
    /// The owner dashboard.
    pub dash: Dash,
    /// A room link was opened (pasted, or given at start): the room it means, for the window to choose.
    /// The number counts up with each, so the window takes each one once.
    pub link_pick: (u64, String),
    /// The microphone's keys for every window, as chosen in the icon's menu (mic_keys.rs).
    pub sys_keys: mic_keys::SysKeys,
    /// "Calls ring on this computer" (CALLS.md): on unless switched off, kept in account.json.
    pub calls: bool,
    /// The address book as the site last sent it, whether it was read since the login, and whether a
    /// request came in since (the join stream said so): then it is read again.
    pub book: api::Book,
    pub book_loaded: bool,
    pub book_stale: bool,
    /// The call ringing for you now (in a room the room plays the ring once every 7 s: in_room).
    pub ring: Option<Ringing>,
    /// The calls you placed from the room you are in, and what the site last said about the last try.
    pub placed: Vec<api::Placed>,
    pub placed_msg: String,
    pub placed_err: bool,
    /// The newer, signed version on offer (0.6.6, update.rs); looked for outside a room only.
    pub update: Option<crate::update::Offer>,
    /// What the update notice says ("… is available.", "Downloading…", what went wrong); empty: no notice.
    pub update_msg: String,
    pub update_err: bool,
    /// Downloading and checking, then starting the new version: no second click meanwhile.
    pub update_busy: bool,
}

/// A call ringing for you, and what this device is doing with it.
#[derive(Clone, Debug, Default)]
pub struct Ringing {
    pub call: api::Incoming,
    /// This device picked it up (the answer is on its way, or an encrypted room's password is asked for):
    /// the site's "answered" for it is this device's own.
    pub answering: bool,
    pub msg: String,
    pub err: bool,
}

/// How the room thread goes into a room: the join card, or answering the call that rings.
pub enum Via {
    Join { room: api::RoomInfo, name: String, password: String },
    /// The call in State::ring, with an encrypted room's password (or "").
    Answer(String),
}

/// The owner dashboard, as the site hands it to the app (api.rs `dashboard`).
#[derive(Clone, Debug, Default)]
pub struct Dash {
    /// Everything the dashboard shows, in the site's own words. None until it was read.
    pub data: Option<Value>,
    /// Counts up with each reading.
    pub rev: u32,
    /// The site does not hand its dashboard to the app (it has not been taught to yet).
    pub off: bool,
    pub busy: bool,
    /// What the last form answered, and which form it was (its "action").
    pub msg: String,
    pub err: bool,
    pub action: String,
    /// A personal link, shown this once: the link, whose it is, whether it replaces an older one.
    pub link: String,
    pub link_name: String,
    pub relinked: bool,
}

/// Which card the window should turn to.
#[derive(Clone, Debug, PartialEq)]
pub enum Nav {
    Join,
    /// The individual login, with this name filled in and this note under it.
    Login { name: String, note: String },
    /// "Choose your password", for the personal link with this key.
    Setup { key: String, name: String },
}

pub enum Cmd {
    /// Ask the site for the room list now (it is asked every 10 s anyway).
    #[allow(dead_code)]
    Refresh,
    /// A room link (its #part, see `room_token`): find the room it means and choose it, or say it is gone.
    RoomLink(String),
    /// The room the window has chosen: keep asking for it, so an unlisted room or someone's private room
    /// (listed only for whoever names it) stays in the list.
    KeepRoom(String),
    Join { room: api::RoomInfo, name: String, password: String },
    Leave,
    /// The Mute button, the M key, the system-wide key for it: the microphone the other way round.
    MuteFlip,
    /// A key that talks while it is held went down (true) or up (mic_keys.rs).
    Talk(mic_keys::Hold, bool),
    /// The system-wide keys were chosen in the icon's menu.
    #[cfg_attr(not(windows), allow(dead_code))]
    SysKeys(mic_keys::SysKeys),
    Mic(Option<String>),
    /// Another loudspeaker (None: the system's own).
    Out(Option<String>),
    /// "Enable microphone": in a room without a microphone, look for one again.
    MicRetry,
    NoiseSuppression(Ns),
    /// The volume slider, 0 to 100 (50: the others as they arrive).
    Volume(u32),
    Bitrate(u64),
    Login { user: String, password: String, remember: bool },
    Logout,
    Account { current: String, name: String, new_password: String },
    PrivLoad,
    PrivPassword { password: String, listed: bool },
    PrivOpen { listed: bool },
    PrivName(String),
    PrivListed(bool),
    PrivDelete,
    /// "mute", "unmute" or "kick" on someone in the room.
    Moderate { action: &'static str, identity: String },
    ClearCardMsg,
    /// Another room was picked: what stood under the Join button is old.
    ClearJoinMsg,
    /// The window's own word for the line under the Join button ("Link to ... copied.").
    JoinNote(String),
    /// The same for the line in the room.
    RoomNote(String),
    /// "Tell me when someone joins", from the window's switch or the icon's menu.
    Notify(bool),
    /// The owner dashboard: read it.
    DashLoad,
    /// One of the dashboard's forms, field for field. With `secret`, the room is to be end-to-end
    /// encrypted with that password: it is turned into its proof here and never sent.
    DashPost { fields: Vec<(String, String)>, secret: Option<String> },
    /// A personal link (its key): unused, it asks for a password; used, it points to the login.
    OpenLink(String),
    /// The password chosen with a personal link.
    Setup { key: String, name: String, password: String, remember: bool },
    /// The address book: read it.
    BookLoad,
    /// One change to it: "add" (a name), "accept", "decline", "remove" (an account id), "cancel" (a request id).
    Contact { op: &'static str, value: String },
    /// "Calls ring on this computer".
    Calls(bool),
    /// In a room: ring these contacts (account ids) into it.
    Ring(Vec<String>),
    /// Hang up the calls of yours that still ring.
    HangUp,
    /// The call that rings for you: answer it (with an encrypted room's password, or ""), or say no.
    Answer(String),
    Decline,
    /// Look for a newer version now (the icon's menu), and say so when there is none.
    #[cfg_attr(not(windows), allow(dead_code))]
    UpdateCheck,
    /// Take the version on offer: download, check, put it in place, start it, end this one (outside a room).
    Update,
}

pub struct Config {
    pub site: String,
    pub device: String,
    /// Bench tests and screenshots: a test tone instead of a microphone, no sound device touched.
    pub test_tone: bool,
    /// Pictures of the microphone list on a machine without microphones: made-up names (with the test tone only).
    pub fake_mics: Vec<String>,
    /// The same for the loudspeaker list.
    pub fake_outs: Vec<String>,
    /// Bench tests (with the test tone only): the first so many tries find no microphone, as on a computer
    /// where one is plugged in after joining.
    pub test_no_mic: u32,
    pub mic: Option<String>,
    pub out: Option<String>,
    pub noise_suppression: Ns,
    pub volume: u32,
    pub bitrate: u64,
    /// Where the login, the proof of the last join and the notification switch are kept (account.json).
    pub data_dir: Option<PathBuf>,
    pub tray: Tray,
    /// The site's join stream (None: only the join list is looked at).
    pub events_url: Option<String>,
    /// Where the version file and the EXE of an update are (".../download/"; the bench sets its own).
    pub update_base: String,
}

/// What outlasts the app besides the window's own settings: the login (when "Remember me" is ticked)
/// with the owner's cookie, the proof of the last join, the notification switch, the system-wide keys.
/// Never a password.
struct Kept {
    login: Option<Login>,
    owner_cookie: Option<String>,
    grant: String,
    notify: bool,
    sys_keys: mic_keys::SysKeys,
    calls: bool,
}

fn kept(dir: &Option<PathBuf>) -> Kept {
    let v: Value = dir.as_ref().and_then(|d| std::fs::read_to_string(d.join("account.json")).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let login = v.get("login").filter(|l| l.is_object()).map(|l| Login { token: text(l, "token"), name: text(l, "name"), owner: text(l, "token") == "owner" }).filter(|l| !l.token.is_empty());
    Kept {
        owner_cookie: v.get("owner_cookie").and_then(Value::as_str).map(str::to_string).filter(|c| !c.is_empty()),
        grant: text(&v, "grant"),
        notify: v.get("notify").and_then(Value::as_bool).unwrap_or(true), // on from the start, as the current app
        sys_keys: mic_keys::SysKeys::from_ids(&text(&v, "key_flip"), &text(&v, "key_talk")),
        calls: v.get("calls").and_then(Value::as_bool).unwrap_or(true),
        login,
    }
}

/// Writes account.json when something in it changed. From the room's thread only.
fn keep(cfg: &Config, site: &api::Site, st: &Shared, watch: &watch::Shared) {
    let Some(dir) = &cfg.data_dir else { return };
    let (login, remember, keys, calls) = st.lock().map(|s| (s.login.clone(), s.remember, s.sys_keys, s.calls)).unwrap_or((None, false, mic_keys::SysKeys::default(), true));
    let (notify, grant) = watch.lock().map(|w| (w.notify, w.grant.clone())).unwrap_or((true, String::new()));
    let login = login.filter(|_| remember);
    let cookie = login.as_ref().filter(|l| l.owner).and_then(|_| site.owner_cookie());
    let v = json!({
        "login": login.as_ref().map(|l| json!({ "token": l.token, "name": l.name })),
        "owner_cookie": cookie,
        "grant": grant,
        "notify": notify,
        "key_flip": keys.flip_id(),
        "key_talk": keys.talk_id(),
        "calls": calls,
    });
    let text = serde_json::to_string_pretty(&v).unwrap_or_default();
    static LAST: Mutex<String> = Mutex::new(String::new());
    let Ok(mut last) = LAST.lock() else { return };
    if *last == text {
        return;
    }
    let _ = std::fs::create_dir_all(dir);
    match std::fs::write(dir.join("account.json"), &text) {
        Ok(()) => *last = text,
        Err(e) => log::warn!("account not saved: {e}"),
    }
}

/// The last sound of each person, for the rings: their clock (levels.rs) turns it into a spectrum 30
/// times a second. (Your own microphone's sound is in `audio`, where the sound engine hands it over.)
#[derive(Default)]
pub struct Sound {
    /// identity -> the newest samples of what arrives from them (after decryption and decoding)
    pub heard: Mutex<HashMap<String, audio::Tail>>,
    /// The own microphone's level as WebRTC measures it (0..1): what the own ring falls back on
    /// when no samples of it arrive.
    pub own_level: Mutex<f32>,
}

pub type Shared = Arc<Mutex<State>>;

pub struct Handle {
    pub tx: UnboundedSender<Cmd>,
    pub state: Shared,
    /// The newest look at the rings, while in a room.
    pub levels: levels::Shared,
    pub watch: watch::Shared,
}

pub(crate) fn set(st: &Shared, f: impl FnOnce(&mut State)) {
    if let Ok(mut s) = st.lock() {
        f(&mut s);
    }
}

fn card(st: &Shared, msg: &str, err: bool) {
    set(st, |s| {
        s.card_msg = msg.to_string();
        s.card_err = err;
        s.busy = false;
    });
}

pub fn spawn(cfg: Config, ctx: egui::Context) -> Handle {
    let (tx, rx) = unbounded_channel();
    let kept = kept(&cfg.data_dir);
    let state: Shared = Arc::new(Mutex::new(State {
        mic: cfg.mic.clone(),
        out: cfg.out.clone(),
        remember: kept.login.is_some(),
        login: kept.login,
        notify: kept.notify,
        sys_keys: kept.sys_keys,
        calls: kept.calls,
        joined_once: !kept.grant.is_empty(),
        ..Default::default()
    }));
    let watch = watch::new(kept.notify, kept.grant, kept.calls);
    let sound = Arc::new(Sound::default());
    let levels = levels::Shared::default();
    let (st, le, wa, cookie) = (state.clone(), levels.clone(), watch.clone(), kept.owner_cookie);
    let _ = std::thread::Builder::new().name("room".into()).spawn(move || {
        match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
            Ok(rt) => rt.block_on(run(cfg, cookie, rx, st, sound, le, wa, ctx)),
            Err(e) => log::error!("no runtime: {e}"),
        }
    });
    Handle { tx, state, levels, watch }
}

struct Prefs {
    noise_suppression: Ns,
    volume: u32,
    bitrate: u64,
}

/// The mic quality on a weak connection, as the page's QUALITY table: Saver 24 to 16 kbit/s, Standard 48
/// to 24, High 96 to 48.
fn lower(bitrate: u64) -> u64 {
    match bitrate {
        96_000 => 48_000,
        48_000 => 24_000,
        _ => 16_000,
    }
}

/// How long the connection must be good again before the microphone goes back to the chosen quality
/// (the page's UPGRADE_AFTER_MS): a shaky connection does not flap.
const RECOVER_AFTER: Duration = Duration::from_secs(15);

/// Sends the microphone at the chosen quality, or at its lower rate while the connection is weak: at
/// once, without a new join (the page's setBitrate).
fn send_at(st: &Shared, chosen: u64, weak: bool) {
    let now = if weak { lower(chosen) } else { chosen };
    let took = audio::set_send_bitrate(now);
    log::info!(
        "mic quality: {} kbit/s{}{}",
        now / 1000,
        if weak { format!(" for now, the connection is weak ({} when it recovers)", chosen / 1000) } else { String::new() },
        if took { "" } else { " (not taken: no microphone is being sent)" }
    );
    set(st, |s| {
        s.sending = now;
        s.weak = weak;
    });
}

/// Test aid (VOICEROOM_TEST_LINK="8:poor,14:good"): this many seconds after the join, act as if the
/// media server had rated this connection so. The bench's connection is never weak by itself.
fn test_link() -> Vec<(Duration, ConnectionQuality)> {
    let Ok(script) = std::env::var("VOICEROOM_TEST_LINK") else { return Vec::new() };
    script
        .split(',')
        .filter_map(|step| {
            let (secs, word) = step.split_once(':')?;
            let quality = match word.trim() {
                "poor" => ConnectionQuality::Poor,
                "lost" => ConnectionQuality::Lost,
                "good" => ConnectionQuality::Good,
                "excellent" => ConnectionQuality::Excellent,
                _ => return None,
            };
            Some((Duration::from_secs_f32(secs.trim().parse().ok()?), quality))
        })
        .collect()
}

/// The room's plops follow the volume slider as in the page: 0.6 of their level at 50 % and above,
/// quieter below, silent at 0.
fn plop_gain(volume: u32) -> f32 {
    0.6 * (volume as f32 / 50.0).min(1.0)
}

fn who(st: &Shared, guest: &str) -> api::Who {
    match st.lock().ok().and_then(|s| s.login.clone()) {
        Some(l) if l.owner => api::Who::Owner,
        Some(l) => api::Who::Login(l.token),
        None => api::Who::Guest(guest.to_string()),
    }
}

/// The login stopped working (removed, or its password changed elsewhere): back to the general login.
fn logged_out(site: &api::Site, st: &Shared) {
    site.set_owner_cookie(None);
    sound::ring(false);
    set(st, |s| {
        s.login = None;
        s.my_room = None;
        s.book = api::Book::default();
        s.book_loaded = false;
        s.ring = None;
        s.busy = false;
        s.card_msg.clear();
        s.join_msg = LOGGED_OUT.to_string();
        s.join_err = true;
        s.nav = Some(Nav::Join);
    });
}

/// The switch "Tell me when someone joins".
fn set_notify(st: &Shared, watch: &watch::Shared, on: bool) {
    if let Ok(mut w) = watch.lock() {
        w.notify = on;
    }
    set(st, |s| s.notify = on);
    log::info!("tell me when someone joins: {}", if on { "on" } else { "off" });
}

#[allow(clippy::too_many_arguments)]
async fn run(cfg: Config, owner_cookie: Option<String>, mut rx: UnboundedReceiver<Cmd>, st: Shared, sound: Arc<Sound>, levels: levels::Shared, watch: watch::Shared, ctx: egui::Context) {
    let site = match api::Site::new(&cfg.site) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            set(&st, |s| {
                s.join_msg = format!("{e:#}");
                s.join_err = true;
            });
            ctx.request_repaint();
            return;
        }
    };
    site.set_owner_cookie(owner_cookie);
    watch::start(site.clone(), cfg.events_url.clone(), watch.clone(), cfg.tray.clone(), st.clone(), ctx.clone());
    let mut prefs = Prefs { noise_suppression: cfg.noise_suppression, volume: cfg.volume, bitrate: cfg.bitrate };
    audio::start();
    audio::set_volume(prefs.volume);
    if !cfg.test_tone {
        list_mics(&st);
    } else if !cfg.fake_mics.is_empty() {
        let mics = cfg.fake_mics.iter().enumerate().map(|(i, n)| (format!("made-up-{i}"), n.clone())).collect();
        set(&st, |s| s.mics = mics);
    }
    let mut want = Want::default();
    refresh(&site, &st, &mut want).await;
    let mut heard_as = Listened::default();
    heard_as.again(&cfg, &site, &st, &watch).await;
    ctx.request_repaint();
    let mut tick = tokio::time::interval(Duration::from_secs(10));
    tick.tick().await;
    // the update (0.6.6): looked for with the first round, then every six hours; never in a room, because this
    // loop does not run while in one
    let mut looked: Option<std::time::Instant> = None;
    loop {
        tokio::select! {
            cmd = rx.recv() => match cmd {
                None => break,
                Some(Cmd::Refresh) => refresh(&site, &st, &mut want).await,
                Some(Cmd::UpdateCheck) => {
                    looked = Some(std::time::Instant::now());
                    update_check(&cfg, &st, true).await;
                }
                Some(Cmd::Update) => update_run(&cfg, &st).await,
                // into a room by the join card or by answering a call; a call answered while in a room leaves
                // that room for the caller's
                Some(Cmd::Join { room, name, password }) => {
                    let mut via = Via::Join { room, name, password };
                    while let Some(pw) = in_room(&cfg, &site, via, &mut prefs, &mut rx, &st, &sound, &levels, &watch, &ctx).await {
                        via = Via::Answer(pw);
                    }
                    refresh(&site, &st, &mut want).await;
                }
                Some(Cmd::Answer(pw)) => {
                    let mut via = Via::Answer(pw);
                    while let Some(pw) = in_room(&cfg, &site, via, &mut prefs, &mut rx, &st, &sound, &levels, &watch, &ctx).await {
                        via = Via::Answer(pw);
                    }
                    refresh(&site, &st, &mut want).await;
                }
                Some(c @ (Cmd::BookLoad | Cmd::Contact { .. } | Cmd::Calls(_) | Cmd::Decline)) => {
                    calls_cmd(&site, &st, &watch, c).await;
                }
                Some(Cmd::Ring(_)) => set(&st, |s| {
                    s.placed_msg = NOT_IN_ROOM.to_string();
                    s.placed_err = true;
                }),
                Some(Cmd::HangUp) => {}
                Some(Cmd::RoomLink(token)) => {
                    want = Want { token: Some(token), fresh: true };
                    refresh(&site, &st, &mut want).await;
                }
                Some(Cmd::KeepRoom(id)) => {
                    let token = (!id.is_empty() && id != "main").then_some(id);
                    if !want.fresh && want.token != token {
                        // asked at once: at start the list came before this, without the kept room in it
                        want.token = token;
                        if want.token.is_some() {
                            refresh(&site, &st, &mut want).await;
                        }
                    }
                }
                Some(Cmd::Notify(on)) => set_notify(&st, &watch, on),
                Some(Cmd::SysKeys(k)) => set(&st, |s| s.sys_keys = k),
                Some(Cmd::Mic(id)) => set(&st, |s| s.mic = id),
                Some(Cmd::Out(id)) => set(&st, |s| s.out = id),
                Some(Cmd::NoiseSuppression(ns)) => prefs.noise_suppression = ns,
                Some(Cmd::Volume(v)) => {
                    prefs.volume = v;
                    audio::set_volume(v);
                }
                Some(Cmd::Bitrate(b)) => prefs.bitrate = b,
                Some(Cmd::Leave) | Some(Cmd::MuteFlip) | Some(Cmd::Talk(..)) | Some(Cmd::MicRetry) | Some(Cmd::RoomNote(_)) | Some(Cmd::Moderate { .. }) => {}
                Some(Cmd::ClearCardMsg) => card(&st, "", false),
                Some(Cmd::ClearJoinMsg) => set(&st, |s| s.join_msg.clear()),
                Some(Cmd::JoinNote(text)) => set(&st, |s| {
                    s.join_msg = text;
                    s.join_err = false;
                }),
                Some(other) => {
                    account(&site, &st, other).await;
                    refresh(&site, &st, &mut want).await;
                }
            },
            _ = tick.tick() => {
                refresh(&site, &st, &mut want).await;
                // a contact request came in through the join stream: the address book as it is now
                if st.lock().map(|s| s.book_stale && s.login.is_some()).unwrap_or(false) {
                    load_book(&site, &st).await;
                }
                if looked.map_or(true, |t| t.elapsed() >= crate::update::EVERY) {
                    looked = Some(std::time::Instant::now());
                    update_check(&cfg, &st, false).await;
                }
            }
        }
        // logged in or out, or a day went by: the join stream's proof for this account's calls
        heard_as.again(&cfg, &site, &st, &watch).await;
        keep(&cfg, &site, &st, &watch);
        ctx.request_repaint();
    }
}

/// Looks for a newer, signed version (update.rs). `asked`: from the icon's menu, so it also says when there is
/// none or the look failed; the automatic look only ever shows an offer.
async fn update_check(cfg: &Config, st: &Shared, asked: bool) {
    if st.lock().map(|s| s.update_busy).unwrap_or(true) {
        return;
    }
    if asked {
        set(st, |s| {
            s.update_msg = "Checking for updates…".to_string();
            s.update_err = false;
        });
    }
    let said = match crate::update::check(&cfg.update_base).await {
        Ok(Some(o)) => {
            log::info!("update: Voice Room native {} is available (signed, {} bytes)", o.version, o.size);
            set(st, |s| {
                s.update_msg = format!("Voice Room native {} is available.", o.version);
                s.update_err = false;
                s.update = Some(o);
            });
            None
        }
        Ok(None) => {
            log::info!("update: nothing newer than {}", crate::ui::VERSION);
            let msg = format!("Voice Room native {} is the latest version.", crate::ui::VERSION);
            set(st, |s| {
                s.update = None;
                s.update_err = false;
                s.update_msg = if asked { msg.clone() } else { String::new() };
            });
            asked.then_some(msg)
        }
        Err(e) => {
            // an offer found before stays (a look that fails is no reason to take it back)
            log::info!("update: not taken ({e:#})");
            let msg = "Couldn't check for updates.".to_string();
            if asked {
                set(st, |s| {
                    s.update_msg = msg.clone();
                    s.update_err = true;
                });
            }
            asked.then_some(msg)
        }
    };
    // an answer to the menu's question goes again after a while (as on Android)
    if let Some(msg) = said {
        let st = st.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(6)).await;
            set(&st, |s| {
                if s.update_msg == msg && s.update.is_none() {
                    s.update_msg.clear();
                    s.update_err = false;
                }
            });
        });
    }
}

/// Takes the version on offer: looks again first, downloads it beside the EXE, checks size and SHA-256, puts it in
/// place and starts it, then this app ends (update.rs). Only outside a room: the room's loop leaves this command
/// alone. Up to 0.6.8 it took the offer of the last look as it was: a version published since then has another file,
/// and every Update said "The download was not the signed file" until the next look (the owner's 0.6.6 after 0.6.8
/// went up, five tries). A file that is still not the offered one (published during the download) makes it look once
/// more and try that offer once.
async fn update_run(cfg: &Config, st: &Shared) {
    let Some(last) = st.lock().ok().and_then(|s| if s.update_busy { None } else { s.update.clone() }) else { return };
    set(st, |s| {
        s.update_busy = true;
        s.update_err = false;
        s.update_msg = "Checking for updates…".to_string();
    });
    let Some(mut o) = fresh_offer(cfg, st, &last).await else { return };
    let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(std::path::Path::to_path_buf));
    let mut looked_again = false;
    let res: anyhow::Result<bool> = loop {
        set(st, |s| s.update_msg = format!("Downloading Voice Room native {}…", o.version));
        let tried: anyhow::Result<bool> = async {
            let dir = dir.clone().ok_or_else(|| anyhow::anyhow!("where this app lies is unknown"))?;
            let new = crate::update::download(&cfg.update_base, &o, &dir).await?;
            log::info!("update: {} downloaded and checked ({} bytes, SHA-256 {}…)", o.version, o.size, &o.sha256[..16]);
            if cfg!(windows) {
                crate::update::swap_and_start(&new)?;
                Ok(true)
            } else {
                // the Linux build (the bench) stops here: only the Windows app replaces itself
                let _ = std::fs::remove_file(&new);
                Ok(false)
            }
        }
        .await;
        match tried {
            Err(e) if !looked_again && not_the_offer(&e) => {
                looked_again = true;
                log::info!("update: the download was not the offered file ({e:#}); looking once more");
                match crate::update::check(&cfg.update_base).await {
                    Ok(Some(n)) if n != o => {
                        log::info!("update: the offer changed meanwhile: {} → {}", o.version, n.version);
                        set(st, |s| s.update = Some(n.clone()));
                        o = n;
                    }
                    _ => break Err(e),
                }
            }
            other => break other,
        }
    };
    match res {
        Ok(true) => {
            log::info!("update: Voice Room native {} is started, this one ends", o.version);
            cfg.tray.end();
        }
        Ok(false) => {
            log::info!("update: checked; replacing itself is the Windows app's part");
            set(st, |s| {
                s.update_busy = false;
                s.update_msg = format!("Voice Room native {} was downloaded and checked; only the Windows app replaces itself.", o.version);
            });
        }
        Err(e) => {
            let why = format!("{e:#}");
            let mismatch = not_the_offer(&e);
            log::info!("update: not done ({why})");
            set(st, |s| {
                s.update_busy = false;
                s.update_err = true;
                s.update_msg = if why.contains("can't be written") {
                    format!("This folder can't be written to, so the app can't update itself here: get Voice Room native {} from the page.", o.version)
                } else if mismatch {
                    "The download was not the signed file, so nothing was changed.".to_string()
                } else {
                    "The update could not be downloaded, so nothing was changed.".to_string()
                };
            });
        }
    }
}

/// The offer as the version file says right now. None when it offers nothing newer any more (the state says so,
/// and the offer is gone); the offer of the last look when this look fails (a failed look is no reason to drop it).
async fn fresh_offer(cfg: &Config, st: &Shared, last: &crate::update::Offer) -> Option<crate::update::Offer> {
    match crate::update::check(&cfg.update_base).await {
        Ok(Some(o)) => {
            if o != *last {
                log::info!("update: the offer changed since the last look: {} → {}", last.version, o.version);
                set(st, |s| s.update = Some(o.clone()));
            }
            Some(o)
        }
        Ok(None) => {
            log::info!("update: nothing newer than {} any more", crate::ui::VERSION);
            set(st, |s| {
                s.update = None;
                s.update_busy = false;
                s.update_err = false;
                s.update_msg = format!("Voice Room native {} is the latest version.", crate::ui::VERSION);
            });
            None
        }
        Err(e) => {
            log::info!("update: could not look again ({e:#}); taking the offer of the last look");
            Some(last.clone())
        }
    }
}

/// The download was not the file the offer names (update::NotTheOffer), as opposed to a network or folder trouble.
fn not_the_offer(e: &anyhow::Error) -> bool {
    e.chain().any(|c| c.is::<crate::update::NotTheOffer>())
}

/// The join stream brings an account's calls only with a join proof of that account (join.php "listen"):
/// asked for at the start, after each login or logout, and once a day (the site takes one for 90 days).
#[derive(Default)]
struct Listened {
    /// Whose proof the stream has: the login's token, "owner", or "" for none.
    who: String,
    at: Option<std::time::Instant>,
}

impl Listened {
    async fn again(&mut self, cfg: &Config, site: &api::Site, st: &Shared, watch: &watch::Shared) {
        let asker = who(st, "");
        let now_who = match &asker {
            api::Who::Login(t) => t.clone(),
            api::Who::Owner => "owner".to_string(),
            api::Who::Guest(_) => String::new(),
        };
        let stale = self.at.map(|t| t.elapsed() > Duration::from_secs(86_400)).unwrap_or(true);
        if now_who == self.who && !(stale && !now_who.is_empty()) {
            return;
        }
        let grant = if now_who.is_empty() {
            String::new()
        } else {
            match site.listen(&asker, &cfg.device).await {
                Ok(g) => g.unwrap_or_default(),
                Err(e) => {
                    log::info!("calls: no proof to listen with yet ({e:#}); asked again in a minute");
                    self.at = Some(std::time::Instant::now() - Duration::from_secs(86_400 - 60));
                    return;
                }
            }
        };
        log::info!("calls: {}", if grant.is_empty() { "not listened for (no account)" } else { "the join stream listens for this account's calls" });
        if let Ok(mut w) = watch.lock() {
            w.account_grant = grant;
        }
        self.who = now_who;
        self.at = Some(std::time::Instant::now());
        // the book of the account now (or none); a ring of the one before is not this one's
        if self.who.is_empty() {
            set(st, |s| {
                s.book = api::Book::default();
                s.book_loaded = false;
            });
        } else {
            load_book(site, st).await;
        }
    }
}

/// The account behind the address book and the calls; None: a guest (logged out).
fn account_of(st: &Shared) -> Option<api::Who> {
    match who(st, "") {
        api::Who::Guest(_) => None,
        w => Some(w),
    }
}

async fn load_book(site: &api::Site, st: &Shared) {
    let Some(asker) = account_of(st) else { return };
    match site.book(&asker).await {
        Ok(b) => set(st, |s| {
            let before = if s.book_loaded { Some(s.book.incoming.len()) } else { None };
            s.book = b;
            s.book_loaded = true;
            s.book_stale = false;
            s.busy = false;
            // the number on the account name (0.6.3) follows this count
            let n = s.book.incoming.len();
            if before != Some(n) {
                log::info!("contacts: {}", match n {
                    0 => "no request waiting".to_string(),
                    1 => "1 request waiting".to_string(),
                    _ => format!("{n} requests waiting"),
                });
            }
        }),
        Err(e) if e.downcast_ref::<api::JoinRefused>().map(|r| r.status == 401).unwrap_or(false) => logged_out(site, st),
        Err(_) => card(st, NETWORK, true),
    }
}

/// The address book's changes, the "Calls ring on this computer" switch, saying no to a ring: the same in a
/// room and outside one.
async fn calls_cmd(site: &api::Site, st: &Shared, watch: &watch::Shared, cmd: Cmd) {
    match cmd {
        Cmd::BookLoad => load_book(site, st).await,
        Cmd::Contact { op, value } => {
            let Some(asker) = account_of(st) else { return };
            // the name for what is said afterwards: the one typed, or the contact's own
            let book = st.lock().map(|s| s.book.clone()).unwrap_or_default();
            let name = if op == "add" {
                value.trim().to_string()
            } else {
                book.contacts.iter().chain(book.incoming.iter()).find(|c| c.id == value).map(|c| c.name.clone()).unwrap_or_default()
            };
            set(st, |s| s.busy = true);
            let said = match site.contact(&asker, op, &value).await {
                Ok((200, _, state)) => match (op, state.as_str()) {
                    ("add", "connected") | ("accept", _) => Some((format!("{name} is in your contacts now."), false)),
                    ("add", _) => Some((format!("Request sent to {name}. Once it is accepted, you can call each other."), false)),
                    ("remove", _) => Some((format!("{name} is no longer in your contacts."), false)),
                    _ => None,
                },
                Ok((401, _, _)) => return logged_out(site, st),
                Ok((429, _, _)) => Some((LIMITED.to_string(), true)),
                Ok((_, code, _)) => Some((
                    match code.as_str() {
                        "self" => CONTACT_SELF.to_string(),
                        "already" => format!("{name} is in your contacts already."),
                        "full" => CONTACT_FULL.to_string(),
                        "name" => BAD_NAME.to_string(),
                        "request" => CONTACT_GONE.to_string(),
                        _ => DID_NOT_WORK.to_string(),
                    },
                    true,
                )),
                Err(_) => Some((NETWORK.to_string(), true)),
            };
            let (text, err) = said.unwrap_or_default();
            card(st, &text, err);
            load_book(site, st).await;
        }
        Cmd::Calls(on) => {
            set(st, |s| s.calls = on);
            if let Ok(mut w) = watch.lock() {
                w.calls = on;
            }
            if !on {
                ring_off(st, None);
            }
            log::info!("calls ring on this computer: {}", if on { "on" } else { "off" });
        }
        Cmd::Decline => {
            let ring = st.lock().ok().and_then(|s| s.ring.clone());
            if let (Some(r), Some(asker)) = (ring, account_of(st)) {
                if let Ok(mut w) = watch.lock() {
                    w.ended.insert(r.call.id.clone());
                }
                ring_off(st, Some(&r.call.id));
                match site.call_end(&asker, "decline", &r.call.id).await {
                    Ok(state) => log::info!("call declined (the site: {state})"),
                    Err(e) => log::warn!("the site did not hear the no: {e:#}"),
                }
            }
        }
        _ => {}
    }
}

/// An answered call's line says "Joined" this long, then goes.
const JOINED_SHOWN: Duration = Duration::from_secs(60);

/// The caller sees a callee only while it rings and once they joined (owner 2026-11-24: «The account called is
/// only visible while calling and if joined, not after call didnt come trhough»): "Ringing…", "Answering…", then
/// "Joined" for a minute. Declined, no answer, hung up, in the room already, not a contact: the line goes at once.
fn keep_placed(s: &mut State) {
    let now = std::time::Instant::now();
    s.placed.retain_mut(|c| match c.state.as_str() {
        "ringing" | "answering" => true,
        "answered" => now < *c.joined_until.get_or_insert(now + JOINED_SHOWN),
        _ => false,
    });
}

/// The ring stops (that call's, or any): no card, no sound.
pub(crate) fn ring_off(st: &Shared, id: Option<&str>) {
    let mut was = false;
    set(st, |s| {
        if s.ring.as_ref().map(|r| id.map(|i| r.call.id == i).unwrap_or(true)).unwrap_or(false) {
            s.ring = None;
            was = true;
        }
    });
    if was {
        sound::ring(false);
    }
}

/// Rings contacts into the room you are in (CALLS.md "call ring").
async fn place_calls(site: &api::Site, st: &Shared, room_id: &str, to: &[String]) {
    let Some(asker) = account_of(st) else { return };
    let said = match site.ring(&asker, room_id, to).await {
        Ok(Ok((_, calls))) => {
            log::info!("calls placed: {}", calls.iter().map(|c| c.state.as_str()).collect::<Vec<_>>().join(", "));
            set(st, |s| {
                for c in calls {
                    // the same person again: the newer line replaces the older
                    s.placed.retain(|x| x.to != c.to);
                    s.placed.push(c);
                }
                keep_placed(s); // not rung (here, not a contact): no line
            });
            None
        }
        Ok(Err((401, _))) => return logged_out(site, st),
        Ok(Err((status, code))) => Some(match (status, code.as_str()) {
            (429, "too_many_calls") => CALLS_LIMIT.to_string(),
            (429, _) => LIMITED.to_string(),
            (403, _) => NOT_IN_ROOM.to_string(),
            (404, _) => ROOM_GONE.to_string(),
            (409, "room_full") => ROOM_FULL.to_string(),
            _ => DID_NOT_WORK.to_string(),
        }),
        Err(_) => Some(NETWORK.to_string()),
    };
    set(st, |s| {
        s.placed_err = said.is_some();
        s.placed_msg = said.unwrap_or_default();
    });
}

/// Calls of yours that still ring (or are being picked up).
fn placed_live(st: &Shared) -> Vec<String> {
    st.lock()
        .map(|s| s.placed.iter().filter(|c| !c.id.is_empty() && matches!(c.state.as_str(), "ringing" | "answering")).map(|c| c.id.clone()).collect())
        .unwrap_or_default()
}

/// Lines of calls you placed are still shown (ringing, or "Joined" for a while): the room keeps looking.
fn placed_any(st: &Shared) -> bool {
    st.lock().map(|s| !s.placed.is_empty()).unwrap_or(false)
}

/// How the calls that still ring stand now; lines that are over go (keep_placed).
async fn poll_placed(site: &api::Site, st: &Shared) {
    let ids = placed_live(st);
    if let (false, Some(asker)) = (ids.is_empty(), account_of(st)) {
        if let Ok(states) = site.call_states(&asker, &ids).await {
            set(st, |s| {
                for (id, state) in states {
                    if let Some(c) = s.placed.iter_mut().find(|c| c.id == id) {
                        if c.state != state {
                            log::info!("a call you placed: {} -> {state}", c.state);
                            c.state = state;
                        }
                    }
                }
            });
        }
    }
    set(st, keep_placed);
}

/// Hangs up every call of yours that still rings: their lines go.
async fn hang_up(site: &api::Site, st: &Shared) {
    let Some(asker) = account_of(st) else { return };
    for id in placed_live(st) {
        if let Ok(state) = site.call_end(&asker, "cancel", &id).await {
            set(st, |s| {
                if let Some(c) = s.placed.iter_mut().find(|c| c.id == id) {
                    c.state = state;
                }
            });
        }
    }
    set(st, keep_placed);
}

/// Answering did not bring you in: say why on the ring (it can be tried again), or end it.
fn answer_failed(st: &Shared, e: &anyhow::Error) {
    let (keep, text) = match e.downcast_ref::<engine::NotIn>() {
        Some(engine::NotIn::NeedsPassword) => (true, CALL_PW),
        Some(engine::NotIn::Refused(c)) if c == "auth" => (true, WRONG_PW),
        Some(engine::NotIn::Refused(c)) if c == "rate_limited" => (true, LIMITED),
        Some(engine::NotIn::Refused(c)) if c == "room_full" => (false, ROOM_FULL),
        Some(engine::NotIn::Refused(c)) if c == "room" => (false, ROOM_GONE),
        Some(engine::NotIn::Over(_)) => (false, CALL_OVER),
        Some(_) => (true, SERVER),
        None if e.downcast_ref::<api::NoAnswer>().is_some() => (true, NETWORK),
        None => (true, SERVER),
    };
    log::info!("answering the call: {e:#}");
    set(st, |s| {
        s.phase = Phase::Idle;
        match s.ring.as_mut().filter(|_| keep) {
            Some(r) => {
                r.msg = text.to_string();
                r.err = true;
            }
            None => {
                s.ring = None;
                s.join_msg = text.to_string();
                s.join_err = true;
            }
        }
    });
    if !keep {
        sound::ring(false);
    }
}

/// The room an answered call leads into, as the room list knows it (else as the answer names it).
fn room_info_for(st: &Shared, j: &api::Join) -> api::RoomInfo {
    if let Some(r) = st.lock().ok().and_then(|s| s.rooms.iter().find(|r| r.id == j.room_id).cloned()) {
        return r;
    }
    let kind = if j.room_id == "main" {
        "main"
    } else if j.room_id.starts_with('x') {
        "private"
    } else {
        "owner"
    };
    api::RoomInfo {
        id: j.room_id.clone(),
        name: j.room_name.clone(),
        kind: kind.to_string(),
        pw: false,
        e2ee: j.e2ee,
        own: false,
        mine: false,
        unlisted: true,
        people: None,
        link: String::new(),
    }
}

/// The room asked for by its link or kept by the window (join.php "want"): the site lists an unlisted room, or
/// someone's private room, only for whoever names it.
#[derive(Default)]
struct Want {
    token: Option<String>,
    /// A link was just opened: choose the room it means, or say that it is gone.
    fresh: bool,
}

async fn refresh(site: &api::Site, st: &Shared, want: &mut Want) {
    match site.rooms_as(want.token.as_deref(), &who(st, "")).await {
        Ok((list, resolved)) => {
            let fresh = std::mem::take(&mut want.fresh);
            // from now on the room is asked for by its id; one that is gone is not asked for again
            want.token = resolved.clone().filter(|id| id != "main");
            set(st, |s| {
                s.rooms = list;
                if !s.rooms_loaded && s.join_msg == NETWORK {
                    s.join_msg.clear();
                    s.join_err = false;
                }
                s.rooms_loaded = true;
                if fresh {
                    match &resolved {
                        Some(id) => {
                            s.link_pick = (s.link_pick.0 + 1, id.clone());
                            s.join_msg.clear();
                            s.join_err = false;
                        }
                        None => {
                            s.join_msg = ROOM_GONE.to_string();
                            s.join_err = true;
                        }
                    }
                }
            })
        }
        Err(e) => {
            log::warn!("room list: {e:#}");
            set(st, |s| {
                if !s.rooms_loaded {
                    s.join_msg = NETWORK.to_string();
                    s.join_err = true;
                }
            });
        }
    }
}

/// A room link's #part, read as the page reads it (app.js takeRoomFromHash): `#r=<id>` (main, or r or x and
/// ten hex digits), or an owner room's name or a private room's name-id (`#games`, `#annas-room-x0123456789`),
/// which the site resolves. Only from a link to this site, or a bare #part: a name with a # in it is no link.
/// None for a personal link (#k=...), which goes its own way.
pub fn room_token(text: &str, site: &str) -> Option<String> {
    let (before, frag) = text.trim().split_once('#')?;
    if frag.starts_with("k=") {
        return None;
    }
    let host = site.split("://").nth(1).unwrap_or(site).trim_end_matches('/');
    let before = before.trim();
    if !before.is_empty() && (host.is_empty() || !before.contains(host)) {
        return None;
    }
    for part in frag.split('&') {
        if let Some(id) = part.strip_prefix("r=") {
            let hex = |c: u8| c.is_ascii_digit() || (b'a'..=b'f').contains(&c);
            let ok = id == "main" || (id.len() == 11 && matches!(id.as_bytes()[0], b'r' | b'x') && id.bytes().skip(1).all(hex));
            return ok.then(|| id.to_string());
        }
    }
    let ok = !frag.is_empty()
        && frag.len() <= 64
        && frag.as_bytes()[0].is_ascii_alphanumeric()
        && frag.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-');
    ok.then(|| frag.to_ascii_lowercase())
}

fn my_room(v: &Value) -> Option<MyRoom> {
    let r = v.get("room")?;
    if !r.is_object() {
        return None;
    }
    let text = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let flag = |k: &str| r.get(k).and_then(Value::as_bool).unwrap_or(false);
    Some(MyRoom { link: text("link"), name: text("name"), label: text("label"), open: flag("open"), listed: flag("listed") })
}

/// Logging in and out, the account, the own private room: everything that is not the room itself.
async fn account(site: &api::Site, st: &Shared, cmd: Cmd) {
    let login = st.lock().ok().and_then(|s| s.login.clone());
    let token = login.as_ref().map(|l| l.token.clone()).unwrap_or_default();
    set(st, |s| s.busy = true);
    // one request; None = the site did not answer
    let ask = |body: Value| async move { site.post(&body).await.ok() };
    match cmd {
        Cmd::Login { user, password, remember } => {
            card(st, CHECKING, false);
            set(st, |s| s.busy = true);
            match ask(json!({ "user": user, "password": password, "remember": remember })).await {
                None => card(st, NETWORK, true),
                Some((200, j)) => {
                    let token = j.get("login").and_then(Value::as_str).unwrap_or("").to_string();
                    let name = j.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                    if token.is_empty() {
                        return card(st, SERVER, true);
                    }
                    let owner = token == "owner";
                    log::info!("logged in as {}", if owner { "the owner" } else { "an individual login" });
                    set(st, |s| {
                        s.login = Some(Login { token: token.clone(), name, owner });
                        s.remember = remember;
                        s.card_msg.clear();
                        s.busy = false;
                        s.join_msg.clear();
                        s.nav = Some(Nav::Join);
                    });
                    if !owner {
                        load_private(site, st, &token).await;
                    }
                }
                Some((429, _)) => card(st, LIMITED, true),
                Some((423, _)) => card(st, OWNER_PAUSED, true),
                Some(_) => card(st, BAD_LOGIN, true),
            }
        }
        Cmd::DashLoad => dash_load(site, st).await,
        Cmd::DashPost { mut fields, secret } => {
            let action = fields.iter().find(|f| f.0 == "action").map(|f| f.1.clone()).unwrap_or_default();
            set(st, |s| {
                s.dash.busy = true;
                s.dash.action = action.clone();
                s.dash.msg.clear();
                s.dash.link.clear();
            });
            let fail = |text: &str| {
                set(st, |s| {
                    s.dash.msg = text.to_string();
                    s.dash.err = true;
                    s.dash.busy = false;
                    s.busy = false;
                })
            };
            if let Some(password) = secret {
                // an end-to-end encrypted room: a fresh salt, and only the proof goes to the site
                let iter = st.lock().ok().and_then(|s| s.dash.data.as_ref().and_then(|d| d.get("iter").and_then(Value::as_u64))).unwrap_or(0) as u32;
                let Some(salt) = keys::new_salt().filter(|s| keys::acceptable(s, iter)) else { return fail(SERVER) };
                let (pw, salt2) = (password, salt.clone());
                let Ok(k) = tokio::task::spawn_blocking(move || keys::derive(&pw, &salt2, iter)).await else { return fail(SERVER) };
                fields.retain(|f| f.0 != "password");
                for (k, v) in [("e2ee", "1".to_string()), ("salt", salt), ("iter", iter.to_string()), ("auth", k.auth)] {
                    fields.push((k.to_string(), v));
                }
            }
            match site.dashboard_post(&fields).await {
                Err(_) => fail(NETWORK),
                Ok((401, _)) => logged_out(site, st),
                Ok((429, _)) => fail(LIMITED),
                Ok((200, v)) if v.is_object() => {
                    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                    if v.get("out").and_then(Value::as_bool) == Some(true) {
                        // signed out (on all devices): back to the public front door
                        site.set_owner_cookie(None);
                        set(st, |s| {
                            s.login = None;
                            s.dash = Dash::default();
                            s.busy = false;
                            s.join_msg = text("msg");
                            s.join_err = false;
                            s.nav = Some(Nav::Join);
                        });
                        return;
                    }
                    set(st, |s| {
                        s.dash.msg = text("msg");
                        s.dash.err = v.get("err").and_then(Value::as_bool).unwrap_or(false);
                        s.dash.link = text("link");
                        s.dash.link_name = text("name");
                        s.dash.relinked = v.get("relinked").and_then(Value::as_bool).unwrap_or(false);
                    });
                    dash_load(site, st).await;
                }
                Ok(_) => fail(SERVER),
            }
        }
        Cmd::OpenLink(key) => {
            card(st, CHECKING, false);
            set(st, |s| s.busy = true);
            match ask(json!({ "setup": key, "check": true })).await {
                None => card(st, NETWORK, true),
                Some((200, j)) => {
                    let name = j.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                    card(st, "", false);
                    set(st, |s| s.nav = Some(Nav::Setup { key, name }));
                }
                Some((401, j)) if j.get("error").and_then(Value::as_str) == Some("used") => {
                    let name = j.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                    card(st, "", false);
                    let same = login.as_ref().map(|l| l.name == name).unwrap_or(false); // already logged in as them
                    if !same {
                        set(st, |s| s.nav = Some(Nav::Login { name, note: LINK_USED.to_string() }));
                    }
                }
                Some((429, _)) => card(st, LIMITED, true),
                Some(_) => card(st, BAD_LINK, true),
            }
        }
        Cmd::Setup { key, name, password, remember } => {
            card(st, CHECKING, false);
            set(st, |s| s.busy = true);
            match ask(json!({ "setup": key, "newpw": password, "name": name })).await {
                None => card(st, NETWORK, true),
                Some((200, j)) => {
                    let token = j.get("login").and_then(Value::as_str).unwrap_or("").to_string();
                    let name = j.get("name").and_then(Value::as_str).unwrap_or(&name).to_string();
                    if token.is_empty() {
                        return card(st, SERVER, true);
                    }
                    set(st, |s| {
                        s.login = Some(Login { token: token.clone(), name, owner: false });
                        s.remember = remember;
                        s.busy = false;
                        s.card_msg.clear();
                        s.join_msg = PW_SAVED.to_string();
                        s.join_err = false;
                        s.nav = Some(Nav::Join);
                    });
                    load_private(site, st, &token).await;
                }
                Some((401, j)) if j.get("error").and_then(Value::as_str) == Some("used") => {
                    let name = j.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                    card(st, "", false);
                    set(st, |s| s.nav = Some(Nav::Login { name, note: LINK_USED.to_string() }));
                }
                Some((409, _)) => card(st, NAME_TAKEN, true),
                Some((429, _)) => card(st, LIMITED, true),
                Some((400, j)) => card(st, if j.get("error").and_then(Value::as_str) == Some("name") { BAD_NAME } else { PW_SHORT }, true),
                Some((401, _)) => card(st, BAD_LINK, true),
                Some(_) => card(st, SERVER, true),
            }
        }
        Cmd::Logout => {
            if !token.is_empty() {
                let _ = ask(json!({ "logout": token })).await; // the server forgets this device's login
            }
            site.set_owner_cookie(None);
            set(st, |s| {
                s.login = None;
                s.my_room = None;
                s.busy = false;
                s.card_msg.clear();
                s.join_msg.clear();
                s.nav = Some(Nav::Join);
            });
        }
        Cmd::Account { current, name, new_password } => {
            card(st, CHECKING, false);
            set(st, |s| s.busy = true);
            match ask(json!({ "account": token, "password": current, "name": name, "newpw": new_password })).await {
                None => card(st, NETWORK, true),
                Some((200, j)) => {
                    let name = j.get("name").and_then(Value::as_str).unwrap_or(&name).to_string();
                    let pw_changed = j.get("changed").and_then(Value::as_array).map(|a| a.iter().any(|c| c.as_str() == Some("password"))).unwrap_or(false);
                    set(st, |s| {
                        if let Some(l) = s.login.as_mut() {
                            l.name = name;
                        }
                        // as the page: back to the join card, the message there
                        s.busy = false;
                        s.card_msg.clear();
                        s.join_msg = if pw_changed { SAVED_PW } else { SAVED }.to_string();
                        s.join_err = false;
                        s.nav = Some(Nav::Join);
                    });
                }
                Some((401, j)) if j.get("error").and_then(Value::as_str) == Some("login") => logged_out(site, st),
                Some((429, _)) => card(st, LIMITED, true),
                Some((409, _)) => card(st, NAME_TAKEN, true),
                Some((401, _)) => card(st, WRONG_CURRENT, true),
                Some((400, j)) => card(st, if j.get("error").and_then(Value::as_str) == Some("name") { BAD_NAME } else { PW_SHORT }, true),
                Some(_) => card(st, SERVER, true),
            }
        }
        Cmd::PrivLoad => {
            card(st, CHECKING, false);
            match ask(json!({ "private": "get", "login": token })).await {
                None => card(st, NETWORK, true),
                Some((401, _)) => logged_out(site, st),
                Some((200, j)) => {
                    set(st, |s| {
                        s.my_room = my_room(&j);
                        s.my_room_rev += 1;
                    });
                    card(st, "", false);
                }
                Some(_) => card(st, SERVER, true),
            }
        }
        Cmd::PrivPassword { password, listed } => {
            let (had, was_open) = st.lock().map(|s| (s.my_room.is_some(), s.my_room.as_ref().map(|r| r.open).unwrap_or(false))).unwrap_or_default();
            card(st, CHECKING, false);
            set(st, |s| s.busy = true);
            // the room's password never leaves this device: a fresh salt, and only the proof goes to the site
            let iter = match ask(json!({ "private": "get", "login": token })).await {
                Some((200, j)) => j.get("iter").and_then(Value::as_u64).unwrap_or(0) as u32,
                Some((401, _)) => return logged_out(site, st),
                _ => return card(st, NETWORK, true),
            };
            let Some(salt) = keys::new_salt() else { return card(st, SERVER, true) };
            if !keys::acceptable(&salt, iter) {
                return card(st, SERVER, true);
            }
            let (pw, salt2) = (password.clone(), salt.clone());
            let Ok(k) = tokio::task::spawn_blocking(move || keys::derive(&pw, &salt2, iter)).await else { return card(st, SERVER, true) };
            match ask(json!({ "private": "set", "login": token, "salt": salt, "iter": iter, "auth": k.auth, "listed": listed })).await {
                None => card(st, NETWORK, true),
                Some((401, _)) => logged_out(site, st),
                Some((200, j)) if my_room(&j).is_some() => {
                    set(st, |s| {
                        s.my_room = my_room(&j);
                        s.my_room_rev += 1;
                    });
                    card(st, if !had { PRIV_MADE } else if was_open { PRIV_LOCKED } else { PRIV_CHANGED }, false);
                }
                Some((429, _)) => card(st, LIMITED, true),
                Some(_) => card(st, SERVER, true),
            }
        }
        Cmd::PrivOpen { listed } => {
            let had = st.lock().map(|s| s.my_room.is_some()).unwrap_or(false);
            private_change(site, st, json!({ "private": "set", "login": token, "open": true, "listed": listed }), |_| if had { PRIV_NOW_OPEN.to_string() } else { PRIV_MADE_OPEN.to_string() }).await;
        }
        Cmd::PrivName(name) => {
            private_change(site, st, json!({ "private": "name", "login": token, "name": name }), |r| {
                format!("Saved. Your room is called {} now; its link changed with it, and the old link still works.", r.name)
            })
            .await;
        }
        Cmd::PrivListed(listed) => {
            private_change(site, st, json!({ "private": "listed", "login": token, "listed": listed }), |r| if r.listed { PRIV_LISTED.to_string() } else { PRIV_UNLISTED.to_string() }).await;
        }
        Cmd::PrivDelete => match ask(json!({ "private": "delete", "login": token })).await {
            None => card(st, NETWORK, true),
            Some((s, _)) if (200..300).contains(&s) => {
                set(st, |s| {
                    s.my_room = None;
                    s.my_room_rev += 1;
                });
                card(st, PRIV_GONE, false);
            }
            Some((401, _)) => logged_out(site, st),
            Some(_) => card(st, SERVER, true),
        },
        _ => set(st, |s| s.busy = false),
    }
}

/// Reads the owner dashboard from the site.
async fn dash_load(site: &api::Site, st: &Shared) {
    set(st, |s| s.dash.busy = true);
    match site.dashboard().await {
        Ok((401, _)) => return logged_out(site, st),
        Ok((200, v)) if v.is_object() => set(st, |s| {
            s.dash.data = Some(v);
            s.dash.rev += 1;
            s.dash.off = false;
        }),
        Ok(_) => set(st, |s| s.dash.off = true), // the site's page, not data: this site does not have the change yet
        Err(_) => set(st, |s| {
            if s.dash.data.is_none() {
                s.dash.msg = NETWORK.to_string();
                s.dash.err = true;
            }
        }),
    }
    set(st, |s| {
        s.dash.busy = false;
        s.busy = false;
    });
}

async fn load_private(site: &api::Site, st: &Shared, token: &str) {
    if let Ok((200, j)) = site.post(&json!({ "private": "get", "login": token })).await {
        set(st, |s| {
            s.my_room = my_room(&j);
            s.my_room_rev += 1;
        });
    }
}

/// One change to the own private room; `done` words the success from the room as it is afterwards.
async fn private_change(site: &api::Site, st: &Shared, body: Value, done: impl FnOnce(&MyRoom) -> String) {
    match site.post(&body).await {
        Err(_) => card(st, NETWORK, true),
        Ok((401, _)) => logged_out(site, st),
        Ok((200, j)) => match my_room(&j) {
            Some(r) => {
                let msg = done(&r);
                set(st, |s| {
                    s.my_room = Some(r);
                    s.my_room_rev += 1;
                });
                card(st, &msg, false);
            }
            None => card(st, SERVER, true),
        },
        Ok((429, _)) => card(st, LIMITED, true),
        Ok((_, j)) => card(st, j.get("message").and_then(Value::as_str).unwrap_or(SERVER), true),
    }
}

/// The microphones as WebRTC's device module sees them.
fn list_mics(st: &Shared) {
    match PlatformAudio::new() {
        Ok(audio) => {
            let mics: Vec<(String, String)> = audio.recording_devices().map(|d| (d.id.as_str().to_string(), d.name)).collect();
            log::info!("microphones: {}", mics.iter().map(|m| m.1.as_str()).collect::<Vec<_>>().join(" | "));
            set(st, |s| s.mics = mics);
        }
        Err(e) => log::warn!("no sound devices: {e:?}"),
    }
}

/// The sound devices for a room: echo cancellation and gain control on, noise suppression as chosen.
/// WebRTC then captures and plays by itself. None: this computer has no sound device at all right now.
fn open_audio(prefs: &Prefs) -> Option<PlatformAudio> {
    let audio = match PlatformAudio::new() {
        Ok(a) => a,
        Err(e) => {
            log::warn!("no sound devices: {e:?}");
            return None;
        }
    };
    let mut ap = AudioProcessingOptions::default();
    ap.echo_cancellation = true;
    ap.auto_gain_control = true;
    // Standard is WebRTC's own filter; with Strong it is off and RNNoise works on the sound instead
    ap.noise_suppression = prefs.noise_suppression == Ns::Standard;
    if let Err(e) = audio.configure_audio_processing(ap) {
        log::warn!("audio processing: {e:?}");
    }
    // LiveKit's switches above only reach a device's built-in effects (none on a computer): WebRTC's own
    // filter and gain control are set here, as a browser sets them for the web app (audio.rs)
    audio::set_engine_filter(prefs.noise_suppression == Ns::Standard);
    audio::set_strong(prefs.noise_suppression == Ns::Strong);
    log::info!(
        "sound processing: echo cancellation {:?}, gain control {:?}, noise suppression {:?}; {}",
        audio.active_aec_type(),
        audio.active_agc_type(),
        audio.active_ns_type(),
        audio::engine_line()
    );
    Some(audio)
}

/// The microphones as they are now, for the list in Options (looked at every few seconds in a room).
fn relist_mics(audio: &PlatformAudio, st: &Shared) {
    let mics: Vec<(String, String)> = audio.recording_devices().map(|d| (d.id.as_str().to_string(), d.name)).collect();
    let changed = st.lock().map(|s| s.mics != mics).unwrap_or(false);
    if changed {
        log::info!("microphones now: {}", mics.iter().map(|m| m.1.as_str()).collect::<Vec<_>>().join(" | "));
        set(st, |s| s.mics = mics);
    }
}

/// The microphone a room records from: the chosen one, else the system's default. False: there is none.
fn choose_mic(audio: &PlatformAudio, st: &Shared) -> bool {
    let devices: Vec<_> = audio.recording_devices().collect();
    set(st, |s| s.mics = devices.iter().map(|d| (d.id.as_str().to_string(), d.name.clone())).collect());
    if devices.is_empty() {
        return false;
    }
    let chosen = st.lock().ok().and_then(|s| s.mic.clone());
    if let Some(id) = chosen {
        match devices.iter().find(|d| d.id.as_str() == id) {
            Some(d) => {
                if let Err(e) = audio.set_recording_device(&d.id) {
                    log::warn!("microphone {}: {e:?}", d.name);
                }
            }
            None => set(st, |s| s.mic = None), // it is gone: the system's default
        }
    }
    true
}

/// The loudspeakers as they are now, for the list in Options. One that was chosen and is gone (unplugged)
/// hands over to the system's own, as on the page.
fn relist_outs(audio: &PlatformAudio, st: &Shared) {
    let devices: Vec<_> = audio.playout_devices().collect();
    let outs: Vec<(String, String)> = devices.iter().map(|d| (d.id.as_str().to_string(), d.name.clone())).collect();
    let (changed, gone) = st.lock().map(|s| (s.outs != outs, s.out.as_ref().is_some_and(|id| !outs.iter().any(|o| &o.0 == id)))).unwrap_or((false, false));
    if changed {
        log::info!("loudspeakers now: {}", outs.iter().map(|o| o.1.as_str()).collect::<Vec<_>>().join(" | "));
        set(st, |s| s.outs = outs);
    }
    if gone {
        match devices.iter().find(|d| d.index == 0).map(|d| audio.switch_playout_device(&d.id)) {
            Some(Ok(())) => log::info!("the chosen loudspeaker is gone: the system's own takes over"),
            other => log::warn!("the chosen loudspeaker is gone, and the system's own did not take over: {other:?}"),
        }
        set(st, |s| s.out = None);
    }
}

/// The loudspeaker a room plays through: the chosen one if it is there, else the system's own. Before
/// anything is played.
fn choose_out(audio: &PlatformAudio, st: &Shared) {
    let devices: Vec<_> = audio.playout_devices().collect();
    log::info!("loudspeakers: {}", devices.iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join(" | "));
    set(st, |s| s.outs = devices.iter().map(|d| (d.id.as_str().to_string(), d.name.clone())).collect());
    let chosen = st.lock().ok().and_then(|s| s.out.clone());
    if let Some(id) = chosen {
        match devices.iter().find(|d| d.id.as_str() == id) {
            Some(d) => match audio.set_playout_device(&d.id) {
                Ok(()) => log::info!("playing through the chosen loudspeaker, {}", d.name),
                Err(e) => log::warn!("loudspeaker {}: {e:?}", d.name),
            },
            None => set(st, |s| s.out = None), // it is gone: the system's own
        }
    }
}

/// Another loudspeaker while the others are being played. When the new one does not work, the one
/// before is taken again, and the page's sentence says so.
fn switch_out(audio: &PlatformAudio, to: Option<&str>, before: Option<&str>) -> Result<(), &'static str> {
    let devices: Vec<_> = audio.playout_devices().collect();
    let find = |id: Option<&str>| devices.iter().find(|d| Some(d.id.as_str()) == id || (id.is_none() && d.index == 0));
    match find(to).map(|d| audio.switch_playout_device(&d.id)) {
        Some(Ok(())) => return Ok(()),
        other => log::warn!("loudspeaker switch: {other:?}"),
    }
    if let Some(Err(e)) = find(before).map(|d| audio.switch_playout_device(&d.id)) {
        log::warn!("and back to the one before: {e:?}");
    }
    Err(OUT_BACK)
}

/// Another microphone while it is being sent. The engine closes the old one before it opens the new one,
/// so when the new one does not work the old one is opened again, as the page does: its two sentences
/// say which of the two you are left with.
fn switch_mic(audio: &PlatformAudio, to: Option<&str>, before: Option<&str>) -> Result<(), &'static str> {
    let devices: Vec<_> = audio.recording_devices().collect();
    let find = |id: Option<&str>| devices.iter().find(|d| Some(d.id.as_str()) == id || (id.is_none() && d.index == 0));
    let was_on = audio.is_recording_initialized();
    match find(to).map(|d| audio.switch_recording_device(&d.id)) {
        Some(Ok(())) => return Ok(()),
        other => log::warn!("microphone switch: {other:?}"),
    }
    // still recording: the old one was never closed (the new one was gone before anything was touched)
    let back = (was_on && audio.is_recording_initialized())
        || find(before).is_some_and(|d| audio.set_recording_device(&d.id).is_ok() && (!was_on || audio.start_recording().is_ok()));
    Err(if back { MIC_BACK } else { MIC_LOST })
}

/// What a try at the microphone needs besides the room.
struct MicNeeds<'a> {
    cfg: &'a Config,
    st: &'a Shared,
    sound: &'a Arc<Sound>,
    stop: &'a Arc<AtomicBool>,
    dtx: bool,
    red: bool,
    e2ee: bool,
}

/// This room's microphone: found, opened and published. Or the page's sentence for why not; the room
/// is heard all the same, and "Enable microphone" (or "Unmute") tries again without rejoining.
async fn start_mic(
    needs: &MicNeeds<'_>,
    room: &Room,
    audio: &mut Option<PlatformAudio>,
    prefs: &Prefs,
    tries: &mut u32,
) -> Result<LocalAudioTrack, &'static str> {
    *tries += 1;
    let mut tone_source = None;
    let track = if needs.cfg.test_tone {
        if *tries <= needs.cfg.test_no_mic {
            log::info!("test: no microphone found (try {})", *tries);
            return Err(MIC_NOT_FOUND);
        }
        let source = NativeAudioSource::new(AudioSourceOptions::default(), 48_000, 1, 200);
        tone_source = Some(source.clone());
        LocalAudioTrack::create_audio_track("microphone", RtcAudioSource::Native(source))
    } else {
        if audio.is_none() {
            *audio = open_audio(prefs); // a sound device may have come since (a headset plugged in)
        }
        let Some(a) = audio.as_ref() else { return Err(MIC_NOT_FOUND) };
        if !choose_mic(a, needs.st) {
            return Err(MIC_NOT_FOUND);
        }
        LocalAudioTrack::create_audio_track("microphone", a.rtc_source())
    };
    let options = engine::publish_options(needs.dtx, needs.red, needs.e2ee, prefs.bitrate);
    // lost packets: RED where the room has it; in an encrypted room on a server reached over UDP, Opus's own
    // second copy (engine.rs `loss_floor`); over TCP nothing is lost
    let floor = engine::loss_floor(needs.red, needs.e2ee);
    log::info!(
        "lost packets: {}",
        match (options.red, floor) {
            (true, 0) => "covered by RED (a copy of each packet in the next)".to_string(),
            (_, 0) => "nothing added (the media server is reached over TCP, or the site does not ask for it)".to_string(),
            (_, n) => format!("Opus carries a second copy of each packet in the next (told to expect at least {n} % lost)"),
        }
    );
    if let Err(e) = room.local_participant().publish_track(LocalTrack::Audio(track.clone()), options).await {
        log::warn!("publish: {e}");
        return Err(MIC_FAILED);
    }
    if let Some(source) = tone_source {
        tone(source, needs.stop.clone());
    }
    own_level(track.clone(), needs.sound.clone(), needs.stop.clone());
    Ok(track)
}

/// What the site or the network said, in the page's words. None: the login no longer works.
fn in_words(e: &anyhow::Error) -> Option<String> {
    if let Some(r) = e.downcast_ref::<api::JoinRefused>() {
        return Some(
            match (r.status, r.code.as_str()) {
                (401, "login") => return None,
                (401, _) => WRONG_PW,
                (429, _) => LIMITED,
                (409, "name_login") => NAME_LOGIN,
                (409, "name_used") => NAME_USED,
                (409, "name_room") => NAME_ROOM,
                (409, _) => NAME_TAKEN,
                (404, _) => ROOM_GONE,
                _ => SERVER,
            }
            .to_string(),
        );
    }
    if e.downcast_ref::<api::NoAnswer>().is_some() {
        return Some(NETWORK.to_string());
    }
    log::warn!("join: {e:#}");
    Some(SERVER.to_string())
}

/// A steady test tone in place of a microphone (bench tests and screenshots).
fn tone(source: NativeAudioSource, stop: Arc<AtomicBool>) {
    tokio::spawn(async move {
        let mut n: u64 = 0;
        while !stop.load(Ordering::Relaxed) {
            let mut frame = AudioFrame::new(48_000, 1, 480);
            for (i, s) in frame.data.to_mut().iter_mut().enumerate() {
                let t = (n + i as u64) as f64 / 48_000.0;
                *s = (0.3 * (2.0 * std::f64::consts::PI * 880.0 * t).sin() * 32767.0) as i16;
            }
            n += 480;
            audio::feed_own(&frame.data); // the tone is this client's own sound: its ring shows it
            if source.capture_frame(&frame).await.is_err() {
                break;
            }
        }
    });
}

/// Keeps the newest samples of what arrives from one person, for their ring.
fn hear(track: RemoteAudioTrack, identity: String, sound: Arc<Sound>) {
    tokio::spawn(async move {
        let mut stream = NativeAudioStream::new(track.rtc_track(), 48_000, 1);
        while let Some(frame) = stream.next().await {
            let Ok(mut heard) = sound.heard.lock() else { break };
            let tail = heard.entry(identity.clone()).or_insert_with(audio::Tail::new);
            audio::note_other(tail.push_piece(frame.data.iter().map(|s| *s as f32 / 32768.0)));
        }
        if let Ok(mut heard) = sound.heard.lock() {
            heard.remove(&identity);
        }
    });
}

/// The own microphone's level, as WebRTC's statistics give it, about twelve times a second.
fn own_level(track: LocalAudioTrack, sound: Arc<Sound>, stop: Arc<AtomicBool>) {
    tokio::spawn(async move {
        let (mut energy, mut seconds, mut told) = (0.0f64, 0.0f64, false);
        let started = std::time::Instant::now();
        let mut warned = false;
        // test aid (VOICEROOM_SENT_LOG=1): once a second, the bitrate the microphone really went out at
        let sent_log = std::env::var_os("VOICEROOM_SENT_LOG").is_some();
        let (mut sent_bytes, mut sent_at): (Option<u64>, std::time::Instant) = (None, std::time::Instant::now());
        let (mut rounds, mut kept) = (0u32, 0u32);
        while !stop.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(80)).await;
            // WebRTC's voice engine sets the microphone's processing its own way whenever the track is
            // attached or unmuted: the browser's way is put back (audio.rs), and the log says so at first
            rounds += 1;
            if rounds % 5 == 1 && audio::keep_engine() {
                kept += 1;
                if kept <= 3 {
                    log::info!("the microphone's processing was put back to a browser's; now {}", audio::engine_line());
                }
            }
            if !told && !warned && !track.is_muted() && started.elapsed() > Duration::from_secs(8) {
                warned = true;
                // for whoever reads the log after a test: the ring stays still and nobody hears you
                log::warn!("no sound from the microphone in the first 8 s (wrong microphone chosen, switched off, or Windows keeps apps from using it)");
            }
            let Ok(stats) = track.get_stats().await else { continue };
            if sent_log && sent_at.elapsed() >= Duration::from_secs(1) {
                let bytes: u64 = stats.iter().filter_map(|s| if let RtcStats::OutboundRtp(o) = s { Some(o.sent.bytes_sent) } else { None }).sum();
                if let Some(before) = sent_bytes {
                    log::info!("sent: {:.1} kbit/s", bytes.saturating_sub(before) as f64 * 8.0 / 1000.0 / sent_at.elapsed().as_secs_f64());
                }
                (sent_bytes, sent_at) = (Some(bytes), std::time::Instant::now());
            }
            for s in stats {
                if let RtcStats::MediaSource(m) = s {
                    // the level over the last stretch, from the running totals; the momentary value as a fallback
                    let (de, dt) = (m.audio.total_audio_energy - energy, m.audio.total_samples_duration - seconds);
                    (energy, seconds) = (m.audio.total_audio_energy, m.audio.total_samples_duration);
                    let level = if dt > 0.0 && de >= 0.0 { (de / dt).sqrt() } else { m.audio.audio_level };
                    if level > 0.01 && !told {
                        told = true;
                        log::info!("the microphone delivers sound");
                    }
                    if let Ok(mut l) = sound.own_level.lock() {
                        *l = level as f32;
                    }
                }
            }
        }
        if let Ok(mut l) = sound.own_level.lock() {
            *l = 0.0;
        }
    });
}

/// The join and leave sounds of the room you are in, by the page's rules (app.js sfx*): a plop when
/// someone joins, the same backwards when someone leaves. Someone whose connection dies gets the leave
/// plop at once (their audio stops arriving, or the media server reports them lost), long before the
/// server drops them, and only once; should they come back after all, the join plop. Only for people
/// seen alive since this device joined: no plop for a ghost.
struct Sfx {
    /// No plop before this moment: the people already in the room fill in, a reconnect settles.
    quiet_until: tokio::time::Instant,
    last: Option<tokio::time::Instant>,
    gone: HashSet<String>,
    alive: HashSet<String>,
    /// identity -> packets received, and when that count last grew
    seen: HashMap<String, (u64, tokio::time::Instant)>,
    /// A plop (or the ring) was just played: the microphone has to stay silent for it, this long.
    played: bool,
    gate_for: Duration,
    /// The volume slider's value: the plops follow it.
    volume: u32,
}

/// A call rings for you while you are in a room: the ring once this often (the page's and Android's "call
/// waiting"), never the loop, which the microphone would carry to the others.
const RING_EVERY: Duration = Duration::from_secs(7);

/// The ring in a room as the page and Android play it: half its level, following the volume slider.
fn ring_gain(volume: u32) -> f32 {
    0.5 * (volume as f32 / 50.0).min(1.0)
}

/// Without any audio packet for this long, someone with their microphone on is gone (Opus sends a little
/// every 400 ms even in silence).
const DROP_AFTER: Duration = Duration::from_millis(2500);

impl Sfx {
    fn new(volume: u32) -> Self {
        Sfx {
            quiet_until: tokio::time::Instant::now() + Duration::from_millis(1500),
            last: None,
            gone: HashSet::new(),
            alive: HashSet::new(),
            seen: HashMap::new(),
            played: false,
            gate_for: sound::LENGTH,
            volume,
        }
    }

    /// The ring once, for a call that rings for you while you are here; the microphone stays silent for it.
    fn ring(&mut self) {
        let gain = ring_gain(self.volume);
        if gain > 0.0 {
            self.played = true;
            self.gate_for = sound::RING_LENGTH;
            log::info!("a call rings here in the room: the ring once, the microphone silent while it sounds");
        }
        sound::play(sound::Plop::Ring, gain);
    }

    fn quiet(&mut self, ms: u64) {
        self.quiet_until = tokio::time::Instant::now() + Duration::from_millis(ms);
    }

    fn play(&mut self, which: sound::Plop) {
        let now = tokio::time::Instant::now();
        if now < self.quiet_until || self.last.map(|t| now - t < Duration::from_millis(700)).unwrap_or(false) {
            return;
        }
        self.last = Some(now);
        let gain = plop_gain(self.volume);
        if gain > 0.0 {
            self.played = true; // only a plop that sounds needs the microphone kept silent
            self.gate_for = sound::LENGTH;
        }
        sound::play(which, gain);
    }

    fn arrived(&mut self, id: &str) {
        self.gone.remove(id);
        self.alive.insert(id.to_string());
        self.play(sound::Plop::Join);
    }

    fn left(&mut self, id: &str) {
        let was_alive = self.alive.remove(id);
        self.seen.remove(id);
        if self.gone.remove(id) || !was_alive {
            return; // played when the connection was lost, or a ghost
        }
        self.play(sound::Plop::Leave);
    }

    fn dropped(&mut self, id: &str) {
        if self.alive.remove(id) {
            self.gone.insert(id.to_string());
            self.play(sound::Plop::Leave);
        }
    }

    fn back(&mut self, id: &str) {
        if self.gone.remove(id) {
            self.play(sound::Plop::Join); // back after all
        }
        self.alive.insert(id.to_string());
    }

    /// Once a second: whose audio still arrives? When everyone's stops at once it is this device's own
    /// connection, not them: no plop then.
    async fn watch(&mut self, room: &Room) {
        let now = tokio::time::Instant::now();
        let (mut stalled, mut live) = (Vec::new(), 0);
        for p in room.remote_participants().values() {
            let id = p.identity().to_string();
            let audio = p.track_publications().values().find(|t| t.kind() == TrackKind::Audio && !t.is_muted()).and_then(|t| t.track());
            let Some(RemoteTrack::Audio(audio)) = audio else {
                // nothing to check (no microphone yet, or muted): taken as alive
                self.seen.remove(&id);
                if !self.gone.contains(&id) {
                    self.alive.insert(id);
                }
                continue;
            };
            let Ok(stats) = audio.get_stats().await else { continue };
            let Some(n) = stats.iter().find_map(|s| match s {
                RtcStats::InboundRtp(i) => Some(i.received.packets_received),
                _ => None,
            }) else {
                continue;
            };
            match self.seen.get(&id).copied() {
                Some((before, since)) if before == n => {
                    if now - since > DROP_AFTER {
                        stalled.push(id);
                    }
                }
                before => {
                    self.seen.insert(id.clone(), (n, now));
                    live += 1;
                    if before.is_some() {
                        self.back(&id); // audio flowing since we started watching: alive (again)
                    }
                }
            }
        }
        if stalled.len() > 1 && live == 0 {
            return;
        }
        for id in stalled {
            self.dropped(&id);
        }
    }
}

/// The media server rated this device's own connection (the page's adapt()).
fn link_rated(quality: ConnectionQuality, weak: &mut bool, recover_at: &mut Option<tokio::time::Instant>, st: &Shared, chosen: u64) {
    match quality {
        ConnectionQuality::Poor | ConnectionQuality::Lost => {
            *recover_at = None;
            if !*weak {
                *weak = true;
                send_at(st, chosen, true);
            }
        }
        ConnectionQuality::Good | ConnectionQuality::Excellent => {
            if *weak && recover_at.is_none() {
                *recover_at = Some(tokio::time::Instant::now() + RECOVER_AFTER);
            }
        }
    }
}

/// As the page's `!isMicrophoneEnabled`: their microphone is muted, or none is published at all (they
/// are in the room without one).
fn mic_muted(p: &RemoteParticipant) -> bool {
    !p.track_publications().values().any(|t| t.source() == TrackSource::Microphone && !t.is_muted())
}

/// Who is in the room, for the window. Who is speaking is each person's own state as the sound engine
/// keeps it: the "speakers changed" event only carries those whose state just changed, not everyone
/// who is speaking.
fn show_people(room: &Room, muted: bool, st: &Shared) {
    let me = room.local_participant();
    let owner = |a: HashMap<String, String>| a.get("person").map(String::as_str) == Some("owner");
    let mut all = vec![Person {
        identity: me.identity().to_string(),
        name: me.name(),
        me: true,
        speaking: me.is_speaking() && !muted,
        muted,
        protected: owner(me.attributes()),
    }];
    let mut others: Vec<Person> = room
        .remote_participants()
        .values()
        .map(|p| Person {
            identity: p.identity().to_string(),
            name: p.name(),
            me: false,
            speaking: p.is_speaking(),
            muted: mic_muted(p),
            protected: owner(p.attributes()),
        })
        .collect();
    others.sort_by_key(|p| p.name.to_lowercase());
    all.extend(others);
    set(st, |s| s.people = all);
}

/// Who may mute and remove in this room, and whom they muted (the only ones they may unmute).
async fn moderation(site: &api::Site, st: &Shared, info: &api::RoomInfo) {
    let login = st.lock().ok().and_then(|s| s.login.clone());
    let mine = info.kind == "private" && info.mine && login.as_ref().map(|l| !l.owner).unwrap_or(false);
    let list = |j: &Value| j.get("muted").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>()).unwrap_or_default();
    if mine {
        let token = login.map(|l| l.token).unwrap_or_default();
        let muted = match site.post(&json!({ "mutes": info.id, "login": token })).await {
            Ok((200, j)) => list(&j),
            _ => Vec::new(),
        };
        set(st, |s| {
            s.moderator = true;
            s.unmutable = muted;
        });
        return;
    }
    let (is_owner, muted) = match site.owner_get().await {
        Ok((200, j)) => (j.get("owner").and_then(Value::as_bool).unwrap_or(false), list(&j)),
        _ => (false, Vec::new()),
    };
    set(st, |s| {
        s.moderator = is_owner;
        s.unmutable = muted;
    });
}

#[allow(clippy::too_many_arguments)]
/// One stay in a room, from the join (or the answered call) to leaving. Some(password): a call was answered
/// in the room, so this one was left for the caller's (with that room's password, if it is encrypted).
async fn in_room(
    cfg: &Config,
    site: &Arc<api::Site>,
    via: Via,
    prefs: &mut Prefs,
    rx: &mut UnboundedReceiver<Cmd>,
    st: &Shared,
    sound: &Arc<Sound>,
    levels: &levels::Shared,
    watch: &watch::Shared,
    ctx: &egui::Context,
) -> Option<String> {
    let answering = match &via {
        Via::Answer(_) => {
            let ring = st.lock().ok().and_then(|s| s.ring.clone())?;
            // picked up here: the site's "answered" from now on is this device's own, and the sound stops
            set(st, |s| {
                if let Some(r) = s.ring.as_mut() {
                    r.answering = true;
                    r.msg.clear();
                    r.err = false;
                }
            });
            sound::ring(false);
            Some(ring)
        }
        Via::Join { .. } => None,
    };
    set(st, |s| {
        s.phase = Phase::Joining;
        s.join_msg.clear();
        s.join_err = false;
        s.room_msg.clear();
        s.room_info.clear();
        s.mic_retry = false;
        s.people.clear();
        s.moderator = false;
        s.unmutable.clear();
    });
    ctx.request_repaint();
    let fail = |msg: String| {
        set(st, |s| {
            s.phase = Phase::Idle;
            s.join_msg = msg;
            s.join_err = true;
        });
        ctx.request_repaint();
        None
    };

    // The sound devices come before the join. Without a microphone the room is joined all the same, as on
    // the page: you hear the others, and "Enable microphone" looks for one again.
    let mut audio = if cfg.test_tone { None } else { open_audio(prefs) };
    if let Some(a) = &audio {
        choose_out(a, st);
    } else if !cfg.fake_outs.is_empty() {
        let outs = cfg.fake_outs.iter().enumerate().map(|(i, n)| (format!("made-up-{i}"), n.clone())).collect();
        set(st, |s| s.outs = outs);
    }
    let (info, prep) = match via {
        Via::Join { room, name, password } => {
            let asker = who(st, &name);
            match engine::prepare(site, &room, &asker, &password, &cfg.device).await {
                Ok(p) => (room, p),
                Err(e) => match in_words(&e) {
                    Some(msg) => return fail(msg),
                    None => {
                        set(st, |s| s.phase = Phase::Idle);
                        logged_out(site, st);
                        return None;
                    }
                },
            }
        }
        Via::Answer(password) => {
            let ring = answering.as_ref()?;
            match engine::prepare_answer(site, &who(st, ""), &ring.call.id, &password, &cfg.device).await {
                Ok(p) => {
                    if let Ok(mut w) = watch.lock() {
                        w.ended.insert(ring.call.id.clone());
                    }
                    set(st, |s| s.ring = None);
                    log::info!("call answered: into the caller's room");
                    (room_info_for(st, &p.join), p)
                }
                Err(e) => {
                    answer_failed(st, &e);
                    ctx.request_repaint();
                    return None;
                }
            }
        }
    };
    let j = prep.join;
    let mut ro = RoomOptions::default();
    // One try, as the page: where a network blocks the room's ports, each try waits 15 s for an answer that
    // never comes, and LiveKit's own three more tries would make it a minute before the message.
    ro.join_retries = 0;
    if j.e2ee {
        match prep.key {
            Some(key) => ro.encryption = Some(engine::e2ee(key)),
            None => return fail(SERVER.to_string()),
        }
    }
    let (room, mut events) = match Room::connect(&j.url, &j.token, ro).await {
        Ok(x) => x,
        Err(e) => {
            log::warn!("connect: {e}");
            return fail(CONNECT_FAIL.to_string());
        }
    };
    log::info!(
        "joined \"{}\"{}, DTX {}",
        j.room_name,
        if j.e2ee { " (end-to-end encrypted)" } else { "" },
        if j.dtx { "on" } else { "off" }
    );
    // The chosen loudspeaker once more, now that the sound engine is up: connecting sets the engine's
    // playing up afresh, on the system's own loudspeaker (seen on the bench: the choice made before the
    // join was logged as taken, and the sound came out of the default one).
    if let Some(a) = &audio {
        let chosen = st.lock().ok().and_then(|s| s.out.clone());
        if chosen.is_some() && switch_out(a, chosen.as_deref(), None).is_err() {
            set(st, |s| s.out = None);
        }
    }
    // "I am in", as the page says it: the site then tells those who asked to be told when someone joins
    if !j.grant.is_empty() {
        let (site, grant) = (site.clone(), j.grant.clone());
        tokio::spawn(async move {
            match site.announce(&grant).await {
                Ok(200) => log::info!("the site knows this join is in the room: the others are told"),
                Ok(status) => log::warn!("the site did not take the news of this join (answer {status})"),
                Err(e) => log::warn!("could not tell the site about this join: {e:#}"),
            }
        });
    }
    // the proof of this join: what "Tell me when someone joins" runs on from now
    if let Ok(mut w) = watch.lock() {
        if !j.grant.is_empty() {
            w.grant = j.grant.clone();
        }
        w.in_room = true;
        w.joined_as(&room.local_participant().name());
    }
    keep(cfg, site, st, watch);

    let stop = Arc::new(AtomicBool::new(false));
    let needs = MicNeeds { cfg, st, sound, stop: &stop, dtx: j.dtx, red: j.red, e2ee: j.e2ee };
    let mut mic_tries = 0;
    // None: no microphone is sent (none found, or it would not start)
    let mut track = match start_mic(&needs, &room, &mut audio, prefs, &mut mic_tries).await {
        Ok(t) => Some(t),
        Err(why) => {
            log::warn!("in the room without a microphone: {why}");
            set(st, |s| {
                s.room_msg = why.to_string();
                s.mic_retry = true;
            });
            None
        }
    };
    // the rings: a look at everyone's sound 30 times a second, on a clock of its own, until this room is left
    levels::start(st.clone(), sound.clone(), levels.clone(), ctx.clone(), stop.clone());

    set(st, |s| {
        s.phase = Phase::Connected;
        s.room_name = j.room_name.clone();
        s.room_link = info.link.clone();
        s.e2ee = j.e2ee;
        s.muted = track.is_none();
        s.sending = prefs.bitrate;
        s.weak = false;
        s.joined_once |= !j.grant.is_empty();
        if let Some(l) = s.login.as_mut() {
            if !j.name.is_empty() {
                l.name = j.name.clone();
            }
        }
    });
    // without a microphone you stand in the room as muted, as on the page
    let mut muted = track.is_none();
    // who holds the microphone open with a key (push-to-talk)
    let mut holds = mic_keys::Holds::default();
    // the join and leave sounds; while one plays, the microphone sends silence (not a mute: nobody sees
    // one), so that the plop never reaches the others through this microphone
    let mut sfx = Sfx::new(prefs.volume);
    let mut sfx_tick = tokio::time::interval(Duration::from_secs(1));
    let mut mics_tick = 0u32;
    let mut gate_until: Option<tokio::time::Instant> = None;
    let mut gated = false;
    // the decryption message clears 6 s after the last report (LiveKit repeats it while frames fail)
    let mut notice_until: Option<tokio::time::Instant> = None;
    // the mic quality on a weak connection, as the page's adapt(): while the media server rates this
    // connection poor or lost the microphone is sent at the chosen quality's lower rate, at once; once
    // it has been good again for 15 s, at the chosen one
    let mut weak = false;
    let mut recover_at: Option<tokio::time::Instant> = None;
    let joined_at = tokio::time::Instant::now();
    let mut link_script = test_link();
    // calls (CALLS.md): the ones you place are looked at every 2 s while they ring; a call that rings for
    // you while you are here plays one plop (through the gate), not the ring; answering it leaves this room
    let mut call_tick = tokio::time::interval(Duration::from_secs(2));
    let mut ring_next: Option<tokio::time::Instant> = None;
    let mut answer_next: Option<String> = None;
    set(st, |s| {
        s.placed.clear();
        s.placed_msg.clear();
    });
    show_people(&room, muted, st);
    moderation(site, st, &info).await;
    ctx.request_repaint();

    let how = loop {
        tokio::select! {
            ev = events.recv() => {
                let Some(ev) = ev else { break LOST };
                match ev {
                    RoomEvent::ActiveSpeakersChanged { .. } => {} // each person's own state is read below
                    RoomEvent::TrackSubscribed { track: RemoteTrack::Audio(a), participant, .. } => {
                        hear(a, participant.identity().to_string(), sound.clone());
                    }
                    RoomEvent::TrackMuted { .. } | RoomEvent::TrackUnmuted { .. } => {
                        let on = st.lock().map(|s| s.moderator).unwrap_or(false);
                        if on {
                            moderation(site, st, &info).await; // who may be unmuted now
                        }
                    }
                    RoomEvent::E2eeStateChanged { participant, state } => {
                        let theirs = participant.identity() != room.local_participant().identity();
                        if theirs && matches!(state, EncryptionState::DecryptionFailed | EncryptionState::MissingKey) {
                            let who = participant.name();
                            set(st, |s| s.room_msg = format!("{who}'s audio can't be decrypted. They may be using an old password of this room."));
                            notice_until = Some(tokio::time::Instant::now() + Duration::from_secs(6));
                        }
                    }
                    RoomEvent::Reconnecting => set(st, |s| s.phase = Phase::Reconnecting),
                    RoomEvent::Reconnected => {
                        sfx.quiet(2000);
                        set(st, |s| s.phase = Phase::Connected);
                    }
                    RoomEvent::ParticipantConnected(p) => sfx.arrived(p.identity().as_str()),
                    RoomEvent::ParticipantDisconnected(p) => sfx.left(p.identity().as_str()),
                    RoomEvent::ConnectionQualityChanged { quality, participant: Participant::Local(_) } => {
                        link_rated(quality, &mut weak, &mut recover_at, st, prefs.bitrate);
                    }
                    RoomEvent::ConnectionQualityChanged { quality, participant: Participant::Remote(p) } => {
                        let id = p.identity().to_string();
                        if quality == ConnectionQuality::Lost {
                            sfx.dropped(&id);
                        } else if sfx.gone.contains(&id) {
                            sfx.back(&id);
                        }
                    }
                    RoomEvent::Disconnected { reason } => {
                        log::info!("disconnected: {reason:?}");
                        break if matches!(reason, livekit::DisconnectReason::ParticipantRemoved | livekit::DisconnectReason::RoomDeleted) { REMOVED } else { LOST };
                    }
                    _ => {}
                }
                // the server may mute this microphone (the owner, or a private room's owner)
                if let Some(server_muted) = track.as_ref().map(|t| t.is_muted()) {
                    if server_muted != muted {
                        muted = server_muted;
                        holds.clear(); // a key still held does not undo it when it comes up
                        set(st, |s| s.muted = muted);
                    }
                }
                show_people(&room, muted, st);
            }
            cmd = rx.recv() => match cmd {
                None | Some(Cmd::Leave) => break LEFT,
                Some(cmd @ (Cmd::MuteFlip | Cmd::Talk(..) | Cmd::MicRetry)) => {
                    // What it means for the microphone as it is now: the button and M turn it the other way
                    // round and end a key's hold; a talk key opens it from muted and mutes it again (mic_keys.rs).
                    let (want, why) = match cmd {
                        Cmd::MuteFlip => {
                            holds.clear();
                            (Some(!muted), "the button or a key")
                        }
                        Cmd::Talk(by, true) => (holds.down(by, muted), "a key is held to talk"),
                        Cmd::Talk(by, false) => (holds.up(by), "the key held to talk is up"),
                        _ => (track.is_none().then_some(false), "Enable microphone"),
                    };
                    if let (Some(m), Some(t)) = (want, track.as_ref()) {
                        muted = m;
                        if m { t.mute() } else { t.unmute() }
                        set(st, |s| s.muted = m);
                        log::info!("microphone: {} ({why})", if m { "muted" } else { "open" });
                    } else if want == Some(false) {
                        // no microphone yet: "Unmute", a key and "Enable microphone" all look for one again
                        match start_mic(&needs, &room, &mut audio, prefs, &mut mic_tries).await {
                            Ok(t) => {
                                log::info!("the microphone is on now ({why})");
                                track = Some(t);
                                muted = false;
                                set(st, |s| {
                                    s.muted = false;
                                    s.mic_retry = false;
                                    s.room_msg.clear();
                                });
                                send_at(st, prefs.bitrate, weak);
                            }
                            Err(why) => set(st, |s| {
                                s.room_msg = why.to_string();
                                s.mic_retry = true;
                            }),
                        }
                    }
                    show_people(&room, muted, st);
                }
                Some(Cmd::RoomNote(text)) => set(st, |s| {
                    s.room_msg.clear();
                    s.room_info = text;
                }),
                Some(Cmd::NoiseSuppression(ns)) => {
                    prefs.noise_suppression = ns;
                    if let Some(a) = &audio {
                        if let Err(e) = a.set_noise_suppression(ns == Ns::Standard, false) {
                            log::warn!("noise suppression: {e:?}");
                        }
                    }
                    audio::set_engine_filter(ns == Ns::Standard);
                    audio::set_strong(ns == Ns::Strong);
                }
                Some(Cmd::Volume(v)) => {
                    prefs.volume = v;
                    sfx.volume = v;
                    audio::set_volume(v);
                }
                Some(Cmd::Mic(id)) => match (&audio, &track) {
                    (Some(a), Some(_)) => {
                        let before = st.lock().ok().and_then(|s| s.mic.clone());
                        match switch_mic(a, id.as_deref(), before.as_deref()) {
                            Ok(()) => set(st, |s| {
                                s.mic = id;
                                s.room_msg.clear();
                            }),
                            Err(why) => set(st, |s| s.room_msg = why.to_string()),
                        }
                    }
                    // not sent yet: the choice is kept for "Enable microphone" (or it is the test tone)
                    _ => set(st, |s| s.mic = id),
                },
                Some(Cmd::Out(id)) => match &audio {
                    Some(a) => {
                        let before = st.lock().ok().and_then(|s| s.out.clone());
                        match switch_out(a, id.as_deref(), before.as_deref()) {
                            Ok(()) => set(st, |s| {
                                s.out = id;
                                s.room_msg.clear();
                            }),
                            Err(why) => set(st, |s| s.room_msg = why.to_string()),
                        }
                    }
                    // the test tone's room has no sound device: the choice is only kept
                    None => set(st, |s| s.out = id),
                },
                Some(Cmd::Bitrate(b)) => {
                    prefs.bitrate = b;
                    send_at(st, b, weak);
                }
                Some(Cmd::Notify(on)) => {
                    set_notify(st, watch, on);
                    keep(cfg, site, st, watch);
                }
                Some(Cmd::SysKeys(k)) => {
                    set(st, |s| s.sys_keys = k);
                    keep(cfg, site, st, watch);
                }
                Some(Cmd::Moderate { action, identity }) => {
                    let login = st.lock().ok().and_then(|s| s.login.clone());
                    let mine = info.kind == "private" && info.mine && login.as_ref().map(|l| !l.owner).unwrap_or(false);
                    let answer = if mine {
                        site.post(&json!({ "moderate": action, "login": login.map(|l| l.token).unwrap_or_default(), "room": info.id, "identity": identity })).await
                    } else {
                        site.owner_post(&json!({ "action": action, "identity": identity, "room": info.id })).await
                    };
                    let said = |j: &Value| j.get("message").and_then(Value::as_str).map(str::to_string);
                    match answer {
                        Ok((200, j)) => set(st, |s| {
                            s.room_msg.clear();
                            s.room_info = said(&j).unwrap_or_default();
                        }),
                        Ok((_, j)) => set(st, |s| s.room_msg = said(&j).unwrap_or_else(|| DID_NOT_WORK.to_string())),
                        Err(_) => set(st, |s| s.room_msg = NETWORK.to_string()),
                    }
                    tokio::time::sleep(Duration::from_millis(700)).await;
                    moderation(site, st, &info).await;
                }
                Some(Cmd::Ring(to)) => {
                    place_calls(site, st, &info.id, &to).await;
                    call_tick.reset();
                }
                Some(Cmd::HangUp) => hang_up(site, st).await,
                Some(Cmd::Answer(pw)) => {
                    answer_next = Some(pw);
                    break TO_CALL;
                }
                Some(c @ (Cmd::BookLoad | Cmd::Contact { .. } | Cmd::Calls(_) | Cmd::Decline)) => {
                    calls_cmd(site, st, watch, c).await;
                    keep(cfg, site, st, watch);
                }
                Some(_) => {}
            },
            _ = call_tick.tick(), if placed_any(st) => poll_placed(site, st).await,
            _ = async { tokio::time::sleep_until(notice_until.unwrap()).await }, if notice_until.is_some() => {
                notice_until = None;
                set(st, |s| s.room_msg.clear());
            }
            _ = async { tokio::time::sleep_until(recover_at.unwrap()).await }, if recover_at.is_some() => {
                recover_at = None;
                weak = false;
                send_at(st, prefs.bitrate, weak);
            }
            _ = async { tokio::time::sleep_until(joined_at + link_script[0].0).await }, if !link_script.is_empty() => {
                let (_, quality) = link_script.remove(0);
                log::info!("test: the connection is rated {quality:?}");
                link_rated(quality, &mut weak, &mut recover_at, st, prefs.bitrate);
            }
            _ = sfx_tick.tick() => {
                sfx.watch(&room).await;
                // a call rings for you (not one this device is picking up): the ring once every 7 s, gated
                let ringing = st.lock().map(|s| s.ring.as_ref().map(|r| !r.answering).unwrap_or(false)).unwrap_or(false);
                if !ringing {
                    ring_next = None;
                } else if ring_next.map(|t| tokio::time::Instant::now() >= t).unwrap_or(true) {
                    ring_next = Some(tokio::time::Instant::now() + RING_EVERY);
                    sfx.ring();
                }
                // a headset plugged in or out: the microphone list follows, as the page's does
                mics_tick += 1;
                if mics_tick % 3 == 0 {
                    if let Some(a) = &audio {
                        relist_mics(a, st);
                        relist_outs(a, st);
                    }
                }
            }
            _ = async { tokio::time::sleep_until(gate_until.unwrap()).await }, if gate_until.is_some() => {
                gate_until = None;
                // a mute pressed in between stays a mute
                let was_gated = std::mem::take(&mut gated);
                if let Some(t) = track.as_ref().filter(|t| was_gated && !t.is_muted()) {
                    t.enable();
                }
            }
        }
        if std::mem::take(&mut sfx.played) {
            // for the plop (or the ring), the time it takes to come out and 0.3 s of room echo; a gate that runs
            // longer already (the ring's) is not cut short
            if let Some(t) = track.as_ref().filter(|t| !gated && !t.is_muted()) {
                t.disable();
                gated = true;
            }
            let until = tokio::time::Instant::now() + sfx.gate_for + Duration::from_millis(100 + 300);
            gate_until = Some(gate_until.map_or(until, |g| g.max(until)));
        }
        ctx.request_repaint();
    };

    stop.store(true, Ordering::Relaxed);
    if let Ok(mut w) = watch.lock() {
        w.in_room = false;
    }
    // a call of yours that still rings would bring someone into a room you are no longer in
    hang_up(site, st).await;
    let _ = room.close().await;
    drop(audio);
    if let Ok(mut heard) = sound.heard.lock() {
        heard.clear();
    }
    log::info!("left the room: {how}");
    for line in levels::pace_lines() {
        log::info!("{line}");
    }
    if let Some(line) = audio::raw_mic_line() {
        log::info!("{line}");
    }
    set(st, |s| {
        s.phase = Phase::Idle;
        s.people.clear();
        s.room_msg.clear();
        s.room_info.clear();
        s.mic_retry = false;
        s.moderator = false;
        s.weak = false;
        s.placed.clear();
        s.placed_msg.clear();
        s.join_msg = how.to_string();
        s.join_err = how != LEFT && how != TO_CALL;
    });
    ctx.request_repaint();
    answer_next
}

#[cfg(test)]
mod tests {
    use super::room_token;

    const SITE: &str = "https://voice.entrosana.com";

    #[test]
    fn a_callee_shows_only_while_it_rings_and_once_joined() {
        let mut s = super::State::default();
        for (id, state) in [("a", "ringing"), ("b", "answering"), ("c", "answered"), ("d", "declined"), ("e", "missed"), ("f", "cancelled"), ("g", "here"), ("h", "not_contact")] {
            s.placed.push(crate::api::Placed { id: id.into(), to: id.into(), name: id.into(), state: state.into(), joined_until: None });
        }
        super::keep_placed(&mut s);
        assert_eq!(s.placed.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        // "Joined" for a minute, then the line goes too
        s.placed[2].joined_until = Some(std::time::Instant::now() - std::time::Duration::from_secs(1));
        super::keep_placed(&mut s);
        assert_eq!(s.placed.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    }

    #[test]
    fn room_links_as_the_page_reads_them() {
        assert_eq!(room_token("https://voice.entrosana.com/#games", SITE).as_deref(), Some("games"));
        assert_eq!(room_token("  https://voice.entrosana.com/#Games ", SITE).as_deref(), Some("games"));
        assert_eq!(room_token("https://voice.entrosana.com/#annas-room-x0123456789", SITE).as_deref(), Some("annas-room-x0123456789"));
        assert_eq!(room_token("https://voice.entrosana.com/#r=x0123456789", SITE).as_deref(), Some("x0123456789"));
        assert_eq!(room_token("voice.entrosana.com/#r=main", SITE).as_deref(), Some("main"));
        assert_eq!(room_token("#lounge", SITE).as_deref(), Some("lounge"));
        assert_eq!(room_token("http://localhost:8790/#lounge", "http://localhost:8790").as_deref(), Some("lounge"));
    }

    #[test]
    fn what_is_no_room_link() {
        assert_eq!(room_token("https://voice.entrosana.com/#k=abcdefghijklmnopqrstuvwxyz", SITE), None); // a personal link
        assert_eq!(room_token("https://voice.entrosana.com/#r=X0123456789", SITE), None); // ids are lower case
        assert_eq!(room_token("https://voice.entrosana.com/#r=x01", SITE), None);
        assert_eq!(room_token("https://example.com/#games", SITE), None); // another site
        assert_eq!(room_token("Max #1 fan", SITE), None); // a name with a # in it
        assert_eq!(room_token("games", SITE), None);
        assert_eq!(room_token("https://voice.entrosana.com/#", SITE), None);
        assert_eq!(room_token("https://voice.entrosana.com/#ga mes", SITE), None);
    }

    #[test]
    fn only_a_file_that_is_not_the_offer_makes_it_look_again() {
        use crate::update::NotTheOffer;
        let e: anyhow::Error = NotTheOffer("the file is larger than the signed size".into()).into();
        assert!(super::not_the_offer(&e));
        assert!(super::not_the_offer(&e.context("the update")), "also under a context");
        assert!(!super::not_the_offer(&anyhow::anyhow!("the download stalled")));
        assert!(!super::not_the_offer(&anyhow::anyhow!("the file is not the signed one (as a plain text)")), "by its type, not its words");
    }
}
