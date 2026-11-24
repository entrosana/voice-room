//! "Tell me when someone joins": as the current Windows app does it (windows/main.go). With the proof
//! of the last join on this computer the app listens to the site's join stream, which writes each join
//! the moment it is announced; while that stream is down it looks at the join list every 30 s instead.
//! A join becomes a Windows notification, "<name> Joined", unless notifications are off, it is your own
//! login on another device, or that name was announced less than a minute ago. Once a minute the icon's
//! tooltip is told who is in the room.
//!
//! Calls (CALLS.md): logged in with "Calls ring on this computer" on, the stream also brings this account's
//! own events, with a join proof of the account (join.php "listen"): a call that rings (the ring sound and a
//! card with Answer and Decline, the window brought up), its end, and a new contact request.
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use eframe::egui;

use crate::{api, session, sound, tray::Tray};

/// The same person reconnecting within a minute is not news (the server waits as long).
const SAY_AGAIN: Duration = Duration::from_secs(60);
/// New joins while the join stream is down.
const FALLBACK_EVERY: Duration = Duration::from_secs(30);
/// Who is in the room, for the icon's tooltip.
const TIP_EVERY: Duration = Duration::from_secs(60);
/// The server pings every 25 s: longer silence means the line is dead.
const STREAM_IDLE: Duration = Duration::from_secs(70);

pub struct Watch {
    /// "Tell me when someone joins" is on.
    pub notify: bool,
    /// The proof of the last join on this computer.
    pub grant: String,
    /// The site refused this proof: wait for the next join.
    bad: String,
    /// You are in a room yourself: the notification comes without its sound.
    pub in_room: bool,
    /// The newest join number seen (-1: none yet, nothing old is announced).
    last: i64,
    /// Who was announced when.
    said: HashMap<String, Instant>,
    /// The join stream is open: no looking needed.
    live: bool,
    /// "Calls ring on this computer".
    pub calls: bool,
    /// A join proof of the account that is logged in (join.php "listen"), "" when none: with it the stream
    /// also brings that account's calls. Preferred over `grant`, which may be a guest's.
    pub account_grant: String,
    /// Calls that ended here (answered, declined, missed): a late word about them changes nothing.
    pub ended: HashSet<String>,
}

pub type Shared = Arc<Mutex<Watch>>;

pub fn new(notify: bool, grant: String, calls: bool) -> Shared {
    Arc::new(Mutex::new(Watch {
        notify,
        grant,
        bad: String::new(),
        in_room: false,
        last: -1,
        said: HashMap::new(),
        live: false,
        calls,
        account_grant: String::new(),
        ended: HashSet::new(),
    }))
}

impl Watch {
    /// Your own join is on the site's join list too: it is not news to you. (An individual login is told
    /// apart by its person; a guest only by the name, so the name counts as just announced.)
    pub fn joined_as(&mut self, name: &str) {
        self.said.insert(name.to_string(), Instant::now());
    }

    /// The proof the stream and the looks go with: the account's own when logged in, else the last join's.
    pub fn stream_grant(&self) -> &str {
        if self.account_grant.is_empty() {
            &self.grant
        } else {
            &self.account_grant
        }
    }

    /// A proof the site has not refused: only then can anything be announced.
    pub fn ready(&self) -> bool {
        let g = self.stream_grant();
        !g.is_empty() && g != self.bad
    }

    /// Something to listen for: join notes, or calls for the account that is logged in.
    fn wanted(&self) -> bool {
        self.notify || (self.calls && !self.account_grant.is_empty())
    }
}

fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Everything a call event needs to reach: the window's state, the icon, a new frame.
#[derive(Clone)]
struct Reach {
    watch: Shared,
    tray: Tray,
    st: session::Shared,
    ctx: egui::Context,
}

/// A call rings for you: its card in the window (brought up), the ring sound outside a room (one plop in a
/// room, played by the room), a notification; and when its time is up unanswered, a missed call.
fn on_call(r: &Reach, call: api::Incoming) {
    let (calls_on, in_room, ended) = r.watch.lock().map(|w| (w.calls, w.in_room, w.ended.contains(&call.id))).unwrap_or((false, false, true));
    if !calls_on || ended || call.until <= unix_now() {
        log::info!("a call: not rung ({})", if !calls_on { "calls are off here" } else if ended { "it is over" } else { "its time is up" });
        return;
    }
    let mut fresh = false;
    session::set(&r.st, |s| {
        let same = s.ring.as_ref().map(|x| x.call.id == call.id).unwrap_or(false);
        let busy = s.ring.as_ref().map(|x| x.answering).unwrap_or(false);
        if same || busy || s.login.is_none() {
            return; // the same ring once more (a reconnect), or this device is picking up another one
        }
        s.ring = Some(session::Ringing { call: call.clone(), ..Default::default() });
        if in_room {
            s.ring_cue += 1;
        }
        fresh = true;
    });
    if !fresh {
        return;
    }
    log::info!("a call rings, {} s left{}", call.until - unix_now(), if in_room { " (in a room: one plop, no ring)" } else { "" });
    if !in_room {
        sound::ring(true);
    }
    r.tray.note(&format!("{} is calling you", call.from), &call.room);
    r.tray.bring_up();
    r.ctx.request_repaint();
    let r = r.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs((call.until - unix_now()).max(0) as u64 + 1)).await;
        let answering = r.st.lock().ok().and_then(|s| s.ring.as_ref().filter(|x| x.call.id == call.id).map(|x| x.answering));
        match answering {
            None => {}                         // answered, declined or ended meanwhile
            Some(false) => missed(&r, &call), // nobody answered here
            Some(true) => {
                // picked up for an encrypted room's password: the site holds the call two minutes for it
                tokio::time::sleep(Duration::from_secs(125)).await;
                let still = r.st.lock().map(|s| s.ring.as_ref().map(|x| x.call.id == call.id).unwrap_or(false)).unwrap_or(false);
                if still {
                    if let Ok(mut w) = r.watch.lock() {
                        w.ended.insert(call.id.clone());
                    }
                    session::ring_off(&r.st, Some(&call.id));
                    r.ctx.request_repaint();
                }
            }
        }
    });
}

/// "Missed call from <name>": in the window under the Join button, and as a notification.
fn missed(r: &Reach, call: &api::Incoming) {
    let first = r.watch.lock().map(|mut w| w.ended.insert(call.id.clone())).unwrap_or(false);
    session::ring_off(&r.st, Some(&call.id));
    if first {
        let text = format!("Missed call from {}", call.from);
        log::info!("a missed call");
        session::set(&r.st, |s| {
            if s.phase == session::Phase::Idle {
                s.join_msg = format!("{text}.");
                s.join_err = false;
            }
        });
        r.tray.note(&text, &call.room);
    }
    r.ctx.request_repaint();
}

/// The site says a call is over: answered (here, or on another device), declined, missed, hung up.
fn on_call_end(r: &Reach, id: &str, why: &str) {
    let ring = r.st.lock().ok().and_then(|s| s.ring.clone()).filter(|x| x.call.id == id);
    let Some(ring) = ring else {
        if let Ok(mut w) = r.watch.lock() {
            w.ended.insert(id.to_string());
        }
        return; // not ringing here (or it ended here already)
    };
    if ring.answering && why == "answered" {
        return; // this device picked it up: the site's "answered" is its own
    }
    log::info!("a call ended: {why}");
    if why == "missed" || why == "cancelled" {
        missed(r, &ring.call);
    } else {
        if let Ok(mut w) = r.watch.lock() {
            w.ended.insert(id.to_string());
        }
        session::ring_off(&r.st, Some(id));
        r.ctx.request_repaint();
    }
}

/// Someone asked to be your contact: a notification, and the address book is read again.
fn on_contact(r: &Reach, from: &str) {
    let in_room = r.watch.lock().map(|w| w.in_room).unwrap_or(false);
    log::info!("a contact request came in");
    session::set(&r.st, |s| s.book_stale = true);
    r.tray.notify(&format!("{from} wants to add you as a contact"), !in_room);
    r.ctx.request_repaint();
}

/// Whose individual login the join proof belongs to ("owner", a person's id, or "" for the room
/// password), so your own other devices are not news.
pub fn grant_person(grant: &str) -> String {
    let head = grant.split('.').next().unwrap_or("");
    URL_SAFE_NO_PAD
        .decode(head.trim_end_matches('='))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v.get("p").and_then(|p| p.as_str()).map(str::to_string))
        .unwrap_or_default()
}

/// The whole notification (owner, 2026-11-09: «just say: "User" Joined . nothing else»).
pub fn joined_text(names: &[String]) -> String {
    if names.is_empty() {
        return String::new();
    }
    format!("{} Joined", names.join(", "))
}

/// Shows "<name> Joined" for joins from the stream or from a look at the list. `up_to` is the newest
/// join number seen; the next stream or look continues after it.
fn announce(watch: &Shared, tray: &Tray, joins: &[api::Joined], up_to: i64) {
    let (names, in_room) = {
        let Ok(mut w) = watch.lock() else { return };
        if up_to > w.last {
            w.last = up_to;
        }
        let me = grant_person(w.stream_grant());
        let mut names = Vec::new();
        for j in joins {
            let why = if !w.notify {
                "notifications are off"
            } else if !me.is_empty() && j.person == me {
                "your own login"
            } else if w.said.get(&j.name).map(|t| t.elapsed() < SAY_AGAIN).unwrap_or(false) {
                "announced less than a minute ago"
            } else {
                ""
            };
            if why.is_empty() {
                log::info!("join number {}: shown", j.n);
                w.said.insert(j.name.clone(), Instant::now());
                names.push(j.name.clone());
            } else {
                log::info!("join number {}: not shown, {why}", j.n);
            }
        }
        (names, w.in_room)
    };
    let text = joined_text(&names);
    if !text.is_empty() {
        // in the room without the sound, as the current app
        tray.notify(&text, !in_room);
    }
}

/// Starts the two watchers on the runtime this is called from.
pub fn start(site: Arc<api::Site>, events_url: Option<String>, watch: Shared, tray: Tray, st: session::Shared, ctx: egui::Context) {
    let reach = Reach { watch: watch.clone(), tray: tray.clone(), st, ctx };
    if let Some(url) = events_url {
        tokio::spawn(stream(site.clone(), url, reach));
    }
    tokio::spawn(look(site, watch, tray));
}

/// Holds the join stream open. While it is down (a network that blocks its port, the server
/// restarting), `look` checks the join list instead.
async fn stream(site: Arc<api::Site>, url: String, reach: Reach) {
    let (watch, tray) = (reach.watch.clone(), reach.tray.clone());
    let mut wait = Duration::from_secs(5);
    loop {
        let (grant, on, ready, last) = match watch.lock() {
            Ok(w) => (w.stream_grant().to_string(), w.wanted(), w.ready(), w.last),
            Err(_) => return,
        };
        if !ready || !on {
            tokio::time::sleep(Duration::from_secs(5)).await;
            continue;
        }
        let end = match site.events(&url, &grant, last).await {
            Ok(None) => {
                if let Ok(mut w) = watch.lock() {
                    w.bad = grant.clone();
                }
                "the join proof was refused".to_string()
            }
            Err(e) => format!("{e:#}"),
            Ok(Some(mut resp)) => {
                if let Ok(mut w) = watch.lock() {
                    w.live = true;
                }
                wait = Duration::from_secs(5);
                log::info!("join stream open");
                let (mut buf, mut event, mut data) = (Vec::<u8>::new(), String::new(), String::new());
                let end = loop {
                    let chunk = match tokio::time::timeout(STREAM_IDLE, resp.chunk()).await {
                        Err(_) => break "silent for too long".to_string(),
                        Ok(Err(e)) => break format!("{e}"),
                        Ok(Ok(None)) => break "ended".to_string(),
                        Ok(Ok(Some(c))) => c,
                    };
                    buf.extend_from_slice(&chunk);
                    if buf.len() > 1 << 16 {
                        break "too much without a line end".to_string();
                    }
                    while let Some(nl) = buf.iter().position(|b| *b == b'\n') {
                        let line: Vec<u8> = buf.drain(..=nl).collect();
                        let line = String::from_utf8_lossy(&line);
                        let line = line.trim_end_matches(['\n', '\r']);
                        if line.is_empty() {
                            if !data.is_empty() {
                                match event.as_str() {
                                    "join" => {
                                        if let Some(j) = api::Site::joined_from(&data) {
                                            announce(&watch, &tray, std::slice::from_ref(&j), j.n);
                                        }
                                    }
                                    "call" => {
                                        if let Some(c) = api::Incoming::from_event(&data) {
                                            on_call(&reach, c);
                                        }
                                    }
                                    "call_end" | "contact" => {
                                        let v: serde_json::Value = serde_json::from_str(&data).unwrap_or_default();
                                        let f = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
                                        if event == "contact" {
                                            on_contact(&reach, &f("from"));
                                        } else if !f("call").is_empty() {
                                            on_call_end(&reach, &f("call"), &f("why"));
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            event.clear();
                            data.clear();
                        } else if let Some(v) = line.strip_prefix("event:") {
                            event = v.trim().to_string();
                        } else if let Some(v) = line.strip_prefix("data:") {
                            data.push_str(v.trim());
                        }
                    }
                    // the settings or the proof changed: start over with what holds now
                    let still = watch.lock().map(|w| w.wanted() && w.stream_grant() == grant).unwrap_or(false);
                    if !still {
                        break "the setting changed".to_string();
                    }
                };
                if let Ok(mut w) = watch.lock() {
                    w.live = false;
                }
                end
            }
        };
        log::info!("join stream closed: {end}");
        tokio::time::sleep(wait).await;
        if wait < Duration::from_secs(60) {
            wait *= 2;
        }
    }
}

/// The icon's tooltip (who is in the room) once a minute, and the join list every 30 s only while
/// the join stream is down.
async fn look(site: Arc<api::Site>, watch: Shared, tray: Tray) {
    let (mut tip_at, mut feed_at): (Option<Instant>, Option<Instant>) = (None, None);
    let due = |at: Option<Instant>, every: Duration| at.map(|t| t.elapsed() >= every).unwrap_or(true);
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let (grant, on, ready, live, last) = match watch.lock() {
            Ok(w) => (w.stream_grant().to_string(), w.notify, w.ready(), w.live, w.last),
            Err(_) => return,
        };
        if !ready {
            continue;
        }
        let refused = |watch: &Shared| {
            if let Ok(mut w) = watch.lock() {
                w.bad = grant.clone();
            }
            log::info!("the site no longer accepts this computer's join proof: notifications wait for the next join");
        };
        if due(tip_at, TIP_EVERY) {
            tip_at = Some(Instant::now());
            match site.peek(&grant).await {
                Ok(Some(names)) => tray.tip(&if names.is_empty() {
                    format!("{}: nobody in the room", crate::tray::TITLE)
                } else {
                    format!("{}: {}", crate::tray::TITLE, names.join(", "))
                }),
                Ok(None) => {
                    refused(&watch);
                    continue;
                }
                Err(_) => {}
            }
        }
        if !on || live || !due(feed_at, FALLBACK_EVERY) {
            continue;
        }
        feed_at = Some(Instant::now());
        match site.feed(&grant, last).await {
            Ok(None) => refused(&watch),
            Ok(Some((n, _))) if last < 0 => announce(&watch, &tray, &[], n), // first look: where the list is now, nothing old announced
            Ok(Some((n, joins))) => announce(&watch, &tray, &joins, n),
            Err(e) => log::debug!("join list: {e:#}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn person_of_a_proof() {
        let head = URL_SAFE_NO_PAD.encode(br#"{"p":"owner","t":1}"#);
        assert_eq!(grant_person(&format!("{head}.sig")), "owner");
        assert_eq!(grant_person("garbage"), "");
        assert_eq!(grant_person(""), "");
    }

    #[test]
    fn a_ring_from_the_stream() {
        let c = api::Incoming::from_event(r#"{"n":3,"call":"abc","from":"Anna","room":"Lounge","room_id":"r0123456789","e2ee":true,"until":1700000030}"#).unwrap();
        assert_eq!((c.id.as_str(), c.from.as_str(), c.room.as_str(), c.room_id.as_str(), c.e2ee, c.until), ("abc", "Anna", "Lounge", "r0123456789", true, 1700000030));
        assert!(api::Incoming::from_event(r#"{"n":3,"from":"Anna"}"#).is_none()); // no call id: nothing to ring
        assert!(api::Incoming::from_event("not json").is_none());
    }

    #[test]
    fn the_proof_the_stream_goes_with() {
        let w = new(false, "join-proof".into(), true);
        let mut w = w.lock().unwrap();
        assert_eq!(w.stream_grant(), "join-proof");
        assert!(!w.wanted()); // join notes off, no account: nothing to listen for
        w.account_grant = "account-proof".into();
        assert_eq!(w.stream_grant(), "account-proof");
        assert!(w.wanted()); // calls for the account
        w.calls = false;
        assert!(!w.wanted());
    }

    #[test]
    fn the_text() {
        assert_eq!(joined_text(&[]), "");
        assert_eq!(joined_text(&["Anna".to_string()]), "Anna Joined");
        assert_eq!(joined_text(&["Anna".to_string(), "Ben".to_string()]), "Anna, Ben Joined");
    }
}
