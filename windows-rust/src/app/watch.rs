//! "Tell me when someone joins": as the current Windows app does it (windows/main.go). With the proof
//! of the last join on this computer the app listens to the site's join stream, which writes each join
//! the moment it is announced; while that stream is down it looks at the join list every 30 s instead.
//! A join becomes a Windows notification, "<name> Joined", unless notifications are off, it is your own
//! login on another device, or that name was announced less than a minute ago. Once a minute the icon's
//! tooltip is told who is in the room.
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};

use crate::{api, tray::Tray};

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
}

pub type Shared = Arc<Mutex<Watch>>;

pub fn new(notify: bool, grant: String) -> Shared {
    Arc::new(Mutex::new(Watch { notify, grant, bad: String::new(), in_room: false, last: -1, said: HashMap::new(), live: false }))
}

impl Watch {
    /// Your own join is on the site's join list too: it is not news to you. (An individual login is told
    /// apart by its person; a guest only by the name, so the name counts as just announced.)
    pub fn joined_as(&mut self, name: &str) {
        self.said.insert(name.to_string(), Instant::now());
    }

    /// A proof the site has not refused: only then can anything be announced.
    pub fn ready(&self) -> bool {
        !self.grant.is_empty() && self.grant != self.bad
    }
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
        let me = grant_person(&w.grant);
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
pub fn start(site: Arc<api::Site>, events_url: Option<String>, watch: Shared, tray: Tray) {
    if let Some(url) = events_url {
        tokio::spawn(stream(site.clone(), url, watch.clone(), tray.clone()));
    }
    tokio::spawn(look(site, watch, tray));
}

/// Holds the join stream open. While it is down (a network that blocks its port, the server
/// restarting), `look` checks the join list instead.
async fn stream(site: Arc<api::Site>, url: String, watch: Shared, tray: Tray) {
    let mut wait = Duration::from_secs(5);
    loop {
        let (grant, on, ready, last) = match watch.lock() {
            Ok(w) => (w.grant.clone(), w.notify, w.ready(), w.last),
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
                            if event == "join" && !data.is_empty() {
                                if let Some(j) = api::Site::joined_from(&data) {
                                    announce(&watch, &tray, std::slice::from_ref(&j), j.n);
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
                    // the setting or the proof changed: start over with what holds now
                    let still = watch.lock().map(|w| w.notify && w.grant == grant).unwrap_or(false);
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
            Ok(w) => (w.grant.clone(), w.notify, w.ready(), w.live, w.last),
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
    fn the_text() {
        assert_eq!(joined_text(&[]), "");
        assert_eq!(joined_text(&["Anna".to_string()]), "Anna Joined");
        assert_eq!(joined_text(&["Anna".to_string(), "Ben".to_string()]), "Anna, Ben Joined");
    }
}
