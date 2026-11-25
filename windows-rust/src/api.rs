//! The site's join endpoint (join.php), as the page and the Android app use it.
//! No Origin header is sent (join.php checks it only when a browser sends one).
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};

pub struct Site {
    join_url: String,
    owner_url: String,
    notify_url: String,
    dash_url: String,
    http: reqwest::Client,
    /// For the join stream: no limit on how long an answer may take (it stays open).
    stream_http: reqwest::Client,
    /// The owner's sign-in cookie (vr_owner), kept here instead of a cookie jar: the site sets it when
    /// the owner logs in, and it goes back with every request while it is known.
    owner_cookie: std::sync::Mutex<Option<String>>,
}

/// Who is asking: a guest by name, an individual login by its token, or the owner (by the cookie).
#[derive(Clone, Debug, PartialEq)]
pub enum Who {
    Guest(String),
    Login(String),
    Owner,
}

#[derive(Debug, Clone)]
pub struct RoomInfo {
    pub id: String,
    pub name: String,
    pub kind: String,
    /// It has its own password.
    pub pw: bool,
    /// End-to-end encrypted: the password becomes "auth" and the key, and never leaves the device.
    pub e2ee: bool,
    /// An owner room with a password of its own (the page's "Password" badge).
    pub own: bool,
    /// This visitor's own private room.
    pub mine: bool,
    /// False only for a room that is kept out of the list (its owner still sees it).
    pub unlisted: bool,
    /// How many people are in it; the site tells only logged-in people.
    pub people: Option<u64>,
    /// The room's link, for "Copy link to this room".
    pub link: String,
}

/// The site refused a join. `code` is join.php's error word ("password", "auth", "name_used", ...).
#[derive(Debug)]
pub struct JoinRefused {
    pub status: u16,
    pub code: String,
    why: String,
}

impl std::fmt::Display for JoinRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "could not join: {}", self.why)
    }
}

impl std::error::Error for JoinRefused {}

/// The site could not be reached at all.
#[derive(Debug)]
pub struct NoAnswer;

impl std::fmt::Display for NoAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the site did not answer")
    }
}

impl std::error::Error for NoAnswer {}

#[derive(Debug, Clone)]
pub struct Join {
    pub url: String,
    pub token: String,
    pub room_id: String,
    pub room_name: String,
    pub e2ee: bool,
    pub identity: String,
    pub name: String,
    /// The server allows RED (a backup copy of the previous packet).
    pub red: bool,
    /// Opus DTX: no packets while the microphone is silent. As join.php says (0.6.8, audio plan 2026-11-25 step 1:
    /// the site says false, so word starts after a pause are not cut); a site without the field keeps it on, as up to 0.6.7.
    pub dtx: bool,
    /// The proof of this join: with it the app may ask who joins (the notifications).
    pub grant: String,
}

/// A join as the site announced it (lib.php feed_add), numbered in order.
#[derive(Debug, Clone)]
pub struct Joined {
    pub n: i64,
    pub name: String,
    /// Whose individual login it was ("owner", a person's id, or "" for the room password).
    pub person: String,
}

fn joined(v: &Value) -> Joined {
    Joined { n: v.get("n").and_then(Value::as_i64).unwrap_or(0), name: s(v, "name"), person: s(v, "person") }
}

/// Someone in the address book (CALLS.md): an account, by its id and name. `pair`: connected by both accepting
/// (only those can be removed); the owner's book also lists every other account (owner 2026-11-24: «Owner sees
/// all also»), not as a pair.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Contact {
    pub id: String,
    pub name: String,
    pub pair: bool,
}

/// The address book: who you are connected with, who asked you, whom you asked (by the name you typed).
#[derive(Debug, Clone, Default)]
pub struct Book {
    pub contacts: Vec<Contact>,
    pub incoming: Vec<Contact>,
    /// (request id, the name as typed)
    pub outgoing: Vec<(String, String)>,
}

/// A call you placed, as the site last said: ringing, answering, answered, declined, missed, cancelled,
/// or not rung at all (here: in the room already; not_contact).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Placed {
    pub id: String,
    pub to: String,
    pub name: String,
    pub state: String,
    /// Answered: its line says "Joined" until then (session.rs keep_placed).
    pub joined_until: Option<std::time::Instant>,
}

/// A call ringing for you (the join stream's "call", or join.php "call incoming").
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Incoming {
    pub id: String,
    /// The caller's name.
    pub from: String,
    pub room: String,
    pub room_id: String,
    pub e2ee: bool,
    /// Until when it rings (Unix seconds).
    pub until: i64,
}

impl Incoming {
    /// From the join stream's "data:" line of an "event: call".
    pub fn from_event(data: &str) -> Option<Incoming> {
        let v: Value = serde_json::from_str(data).ok().filter(Value::is_object)?;
        let call = Incoming {
            id: s(&v, "call"),
            from: s(&v, "from"),
            room: s(&v, "room"),
            room_id: s(&v, "room_id"),
            e2ee: b(&v, "e2ee"),
            until: v.get("until").and_then(Value::as_i64).unwrap_or(0),
        };
        (!call.id.is_empty()).then_some(call)
    }
}

/// What came of answering a call.
#[derive(Debug)]
pub enum Answered {
    /// In: the join itself, as after any join.
    In(Join),
    /// An end-to-end encrypted room: its password is needed (salt and rounds to derive the proof and key).
    NeedsPassword { salt: String, iter: u32 },
    /// Answered elsewhere, declined, missed, hung up, or not yours: the state the site names.
    Over(String),
    /// Refused for another reason: join.php's error word ("auth" wrong password, "room", "room_full", ...).
    Refused(u16, String),
}

/// The account part of a request: the login's token, or the owner's cookie (sent with every request).
fn account_body(who: &Who, mut body: Value) -> Value {
    match who {
        Who::Login(token) => body["login"] = json!(token),
        Who::Owner => body["owner"] = json!(true),
        Who::Guest(_) => {}
    }
    body
}

fn contacts_of(v: &Value, k: &str) -> Vec<Contact> {
    v.get(k)
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|c| Contact { id: s(c, "id"), name: s(c, "name"), pair: c.get("pair").and_then(Value::as_bool).unwrap_or(true) }).collect())
        .unwrap_or_default()
}

fn join_from(v: &Value) -> Result<Join> {
    let j = Join {
        url: s(v, "url"),
        token: s(v, "token"),
        room_id: s(v, "room_id"),
        room_name: s(v, "room_name"),
        e2ee: b(v, "e2ee"),
        identity: s(v, "identity"),
        name: s(v, "name"),
        red: b(v, "red"),
        dtx: v.get("dtx").and_then(Value::as_bool).unwrap_or(true),
        grant: s(v, "grant"),
    };
    if j.url.is_empty() || j.token.is_empty() {
        bail!("the site's answer has no media server address or token");
    }
    Ok(j)
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

fn b(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}

impl Site {
    pub fn new(base: &str) -> Result<Self> {
        let base = base.trim_end_matches('/');
        if !(base.starts_with("https://") || base.starts_with("http://")) {
            bail!("--site must start with http:// or https://");
        }
        let http = reqwest::Client::builder()
            .user_agent(concat!("VoiceRoom-Native/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(20))
            .build()
            .context("could not set up the HTTP client")?;
        let stream_http = reqwest::Client::builder()
            .user_agent(concat!("VoiceRoom-Native/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(10))
            .build()
            .context("could not set up the HTTP client")?;
        Ok(Self {
            join_url: format!("{base}/join.php"),
            owner_url: format!("{base}/owner.php"),
            notify_url: format!("{base}/notify.php"),
            dash_url: format!("{base}/owner"),
            http,
            stream_http,
            owner_cookie: std::sync::Mutex::new(None),
        })
    }

    pub fn set_owner_cookie(&self, value: Option<String>) {
        *self.owner_cookie.lock().unwrap() = value.filter(|v| !v.is_empty());
    }

    pub fn owner_cookie(&self) -> Option<String> {
        self.owner_cookie.lock().unwrap().clone()
    }

    async fn send(&self, mut req: reqwest::RequestBuilder) -> Result<(u16, Value)> {
        if let Some(c) = self.owner_cookie() {
            req = req.header("Cookie", format!("vr_owner={c}"));
        }
        let r = req.send().await.map_err(|e| anyhow::Error::new(e).context(NoAnswer))?;
        // the site signs the owner in (or out) with a cookie
        for v in r.headers().get_all("set-cookie") {
            if let Some(rest) = v.to_str().ok().and_then(|t| t.strip_prefix("vr_owner=")) {
                let value = rest.split(';').next().unwrap_or("").to_string();
                self.set_owner_cookie(if value == "deleted" { None } else { Some(value) });
            }
        }
        let status = r.status().as_u16();
        let text = r.text().await.unwrap_or_default();
        Ok((status, serde_json::from_str(&text).unwrap_or(Value::Null)))
    }

    /// One request to join.php: the answer's status and JSON.
    pub async fn post(&self, body: &Value) -> Result<(u16, Value)> {
        self.send(self.http.post(&self.join_url).json(body)).await
    }

    /// The owner's own interface (owner.php): who the owner muted, and acting on someone in a room.
    pub async fn owner_get(&self) -> Result<(u16, Value)> {
        self.send(self.http.get(&self.owner_url)).await
    }

    pub async fn owner_post(&self, body: &Value) -> Result<(u16, Value)> {
        self.send(self.http.post(&self.owner_url).json(body)).await
    }

    /// The room picker's list. `want` is a link's #part or a room id; the reply says which room it means.
    pub async fn rooms(&self, want: Option<&str>) -> Result<(Vec<RoomInfo>, Option<String>)> {
        self.rooms_as(want, &Who::Guest(String::new())).await
    }

    /// The list as this visitor sees it: a login also gets head counts and its own private room.
    pub async fn rooms_as(&self, want: Option<&str>, who: &Who) -> Result<(Vec<RoomInfo>, Option<String>)> {
        let mut body = json!({ "rooms": true });
        match who {
            Who::Login(token) => body["login"] = json!(token),
            Who::Owner => body["owner"] = json!(true),
            Who::Guest(_) => {}
        }
        if let Some(w) = want.filter(|w| !w.is_empty() && w.len() <= 64) {
            body["want"] = json!(w);
        }
        let (status, v) = self.post(&body).await?;
        if status != 200 {
            bail!("the room list was refused ({status} {})", s(&v, "error"));
        }
        let list = v
            .get("rooms")
            .and_then(Value::as_array)
            .ok_or_else(|| anyhow!("the room list has an unexpected shape"))?
            .iter()
            .map(|r| RoomInfo {
                id: s(r, "id"),
                name: s(r, "name"),
                kind: s(r, "kind"),
                pw: b(r, "pw"),
                e2ee: b(r, "e2ee"),
                own: b(r, "own"),
                mine: b(r, "mine"),
                unlisted: r.get("listed").and_then(Value::as_bool) == Some(false),
                people: r.get("people").and_then(Value::as_u64),
                link: s(r, "link"),
            })
            .collect();
        Ok((list, v.get("want").and_then(Value::as_str).map(str::to_string)))
    }

    /// What a device needs to turn an encrypted room's password into its proof and key.
    pub async fn unlock(&self, room_id: &str) -> Result<(String, u32)> {
        let (status, v) = self.post(&json!({ "unlock": room_id })).await?;
        if status != 200 {
            bail!("this room cannot be unlocked ({status} {})", s(&v, "error"));
        }
        let iter = v.get("iter").and_then(Value::as_u64).unwrap_or(0);
        Ok((s(&v, "salt"), u32::try_from(iter).unwrap_or(0)))
    }

    pub async fn join(&self, body: &Value) -> Result<Join> {
        let (status, v) = self.post(body).await?;
        if status != 200 {
            let code = s(&v, "error");
            let why = match (status, code.as_str()) {
                (401, "auth") => "wrong password for this encrypted room".to_string(),
                (401, _) => "wrong password".to_string(),
                (404, _) => "this room is closed or gone".to_string(),
                (409, "name_used") => "someone in a room goes by this name right now".to_string(),
                (409, "name_login") => "this name belongs to a personal login or the owner".to_string(),
                (409, "name_room") => "this name is a room's name".to_string(),
                (429, _) => "too many failed attempts from this address, try later".to_string(),
                _ => format!("refused ({status} {code})"),
            };
            return Err(JoinRefused { status, code, why }.into());
        }
        join_from(&v)
    }

    /// A join proof for this account on this device without joining a room (join.php "listen"): what the
    /// join stream needs to bring this account's calls. None: no account (logged out meanwhile).
    pub async fn listen(&self, who: &Who, device: &str) -> Result<Option<String>> {
        let (status, v) = self.post(&account_body(who, json!({ "listen": true, "device": device }))).await?;
        match status {
            200 => Ok(Some(s(&v, "grant")).filter(|g| !g.is_empty())),
            401 => Ok(None),
            other => bail!("the site refused to listen for calls ({other})"),
        }
    }

    /// The address book. Err with JoinRefused 401 when the login stopped working.
    pub async fn book(&self, who: &Who) -> Result<Book> {
        let (status, v) = self.post(&account_body(who, json!({ "contacts": "list" }))).await?;
        if status != 200 {
            return Err(JoinRefused { status, code: s(&v, "error"), why: format!("the address book was refused ({status})") }.into());
        }
        let outgoing = v.get("outgoing").and_then(Value::as_array).map(|a| a.iter().map(|o| (s(o, "rid"), s(o, "name"))).collect()).unwrap_or_default();
        Ok(Book { contacts: contacts_of(&v, "contacts"), incoming: contacts_of(&v, "incoming"), outgoing })
    }

    /// One change to the address book: add (by name), accept, decline, cancel (a request id), remove. The
    /// answer's status and error word ("" when it worked) and, for add, "sent" or "connected".
    pub async fn contact(&self, who: &Who, op: &str, value: &str) -> Result<(u16, String, String)> {
        let field = match op {
            "add" => "name",
            "cancel" => "rid",
            _ => "id",
        };
        let (status, v) = self.post(&account_body(who, json!({ "contacts": op, field: value }))).await?;
        Ok((status, s(&v, "error"), s(&v, "state")))
    }

    /// Rings contacts into the room you are in. Ok: until when it rings, and a line per callee.
    pub async fn ring(&self, who: &Who, room_id: &str, to: &[String]) -> Result<std::result::Result<(i64, Vec<Placed>), (u16, String)>> {
        let (status, v) = self.post(&account_body(who, json!({ "call": "ring", "room": room_id, "to": to }))).await?;
        if status != 200 {
            return Ok(Err((status, s(&v, "error"))));
        }
        let calls = v
            .get("calls")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|c| Placed { id: s(c, "id"), to: s(c, "to"), name: s(c, "name"), state: s(c, "state"), joined_until: None }).collect())
            .unwrap_or_default();
        Ok(Ok((v.get("until").and_then(Value::as_i64).unwrap_or(0), calls)))
    }

    /// How your calls stand now: (call id, state).
    pub async fn call_states(&self, who: &Who, ids: &[String]) -> Result<Vec<(String, String)>> {
        let (status, v) = self.post(&account_body(who, json!({ "call": "state", "ids": ids }))).await?;
        if status != 200 {
            bail!("the calls' state was refused ({status})");
        }
        Ok(v.get("calls").and_then(Value::as_array).map(|a| a.iter().map(|c| (s(c, "id"), s(c, "state"))).collect()).unwrap_or_default())
    }

    /// Hang up a call that rings ("cancel", the caller) or say no to one ("decline", the callee).
    pub async fn call_end(&self, who: &Who, op: &str, id: &str) -> Result<String> {
        let (_, v) = self.post(&account_body(who, json!({ "call": op, "id": id }))).await?;
        Ok(s(&v, "state"))
    }

    /// The calls ringing for this account now (the join stream may have been down when they began).
    pub async fn incoming(&self, who: &Who) -> Result<Vec<Incoming>> {
        let (status, v) = self.post(&account_body(who, json!({ "call": "incoming" }))).await?;
        if status != 200 {
            bail!("the incoming calls were refused ({status})");
        }
        Ok(v.get("calls")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|c| Incoming {
                        id: s(c, "id"),
                        from: s(c, "name"),
                        room: s(c, "room"),
                        room_id: s(c, "room_id"),
                        e2ee: b(c, "e2ee"),
                        until: c.get("until").and_then(Value::as_i64).unwrap_or(0),
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    /// Answers a call on this device; `auth` only for an end-to-end encrypted room (after NeedsPassword).
    pub async fn answer(&self, who: &Who, id: &str, device: &str, auth: Option<&str>) -> Result<Answered> {
        let mut body = account_body(who, json!({ "call": "answer", "id": id, "device": device }));
        if let Some(a) = auth {
            body["auth"] = json!(a);
        }
        let (status, v) = self.post(&body).await?;
        let code = s(&v, "error");
        Ok(match (status, code.as_str()) {
            (200, _) => Answered::In(join_from(&v)?),
            (401, "auth") if auth.is_none() => Answered::NeedsPassword {
                salt: s(&v, "salt"),
                iter: u32::try_from(v.get("iter").and_then(Value::as_u64).unwrap_or(0)).unwrap_or(0),
            },
            (409, "over") => Answered::Over(s(&v, "state")),
            _ => Answered::Refused(status, code),
        })
    }

    /// The owner dashboard as data: everything the page at /owner shows, in the site's own words. The site
    /// answers so only when it carries the change in server/ (asked for with a header a web page on
    /// another site cannot send); a site without it answers with its page, which comes back here as null.
    pub async fn dashboard(&self) -> Result<(u16, Value)> {
        self.send(self.http.get(&self.dash_url).header("X-Voice-Room-App", "1")).await
    }

    /// One of the dashboard's forms, field for field as the page sends it: the answer is the message
    /// the page would show afterwards.
    pub async fn dashboard_post(&self, fields: &[(String, String)]) -> Result<(u16, Value)> {
        self.send(self.http.post(&self.dash_url).header("X-Voice-Room-App", "1").form(fields)).await
    }

    /// "I am in": tells the site that this join has reached the room, as the page does. The site checks
    /// with the media server that it is true and then tells those who asked to be told when someone joins.
    pub async fn announce(&self, grant: &str) -> Result<u16> {
        let (status, _) = self.send(self.http.post(&self.notify_url).json(&json!({ "action": "joined", "grant": grant }))).await?;
        Ok(status)
    }

    /// The joins the site announced after number `after` (-1: none, only where the list stands now),
    /// and the newest number. None: the site no longer accepts this join proof.
    pub async fn feed(&self, grant: &str, after: i64) -> Result<Option<(i64, Vec<Joined>)>> {
        let (status, v) = self.post(&json!({ "feed": grant, "after": after })).await?;
        match status {
            200 => {
                let joins = v.get("joins").and_then(Value::as_array).map(|a| a.iter().map(joined).collect()).unwrap_or_default();
                Ok(Some((v.get("n").and_then(Value::as_i64).unwrap_or(after), joins)))
            }
            401 => Ok(None),
            other => bail!("the join list was refused ({other})"),
        }
    }

    /// Who is in the room now, by name. None: the site no longer accepts this join proof.
    pub async fn peek(&self, grant: &str) -> Result<Option<Vec<String>>> {
        let (status, v) = self.post(&json!({ "peek": grant })).await?;
        match status {
            200 => Ok(Some(v.get("people").and_then(Value::as_array).map(|a| a.iter().map(|p| s(p, "name")).collect()).unwrap_or_default())),
            401 => Ok(None),
            other => bail!("the list of people was refused ({other})"),
        }
    }

    /// Opens the join stream (text/event-stream): the server writes each join the moment it is
    /// announced. None: the site no longer accepts this join proof.
    pub async fn events(&self, url: &str, grant: &str, after: i64) -> Result<Option<reqwest::Response>> {
        let mut req = self.stream_http.get(url).header("Accept", "text/event-stream").query(&[("g", grant)]);
        if after >= 0 {
            req = req.query(&[("after", after.to_string())]);
        }
        let r = tokio::time::timeout(Duration::from_secs(20), req.send()).await.map_err(|_| anyhow!("the join stream did not answer"))??;
        match r.status().as_u16() {
            200 => Ok(Some(r)),
            401 => Ok(None),
            other => bail!("the join stream was refused ({other})"),
        }
    }

    /// One event of the join stream, from its "data:" line.
    pub fn joined_from(data: &str) -> Option<Joined> {
        serde_json::from_str::<Value>(data).ok().filter(Value::is_object).map(|v| joined(&v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(extra: Value) -> Value {
        let mut v = json!({"url": "wss://media.example", "token": "t", "room_id": "main", "room_name": "Main room", "red": true});
        v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        v
    }

    #[test]
    fn dtx_as_the_site_says_and_on_without_the_field() {
        assert!(join_from(&reply(json!({}))).unwrap().dtx, "a site without the field: on, as up to 0.6.7");
        assert!(!join_from(&reply(json!({"dtx": false}))).unwrap().dtx);
        assert!(join_from(&reply(json!({"dtx": true}))).unwrap().dtx);
        assert!(join_from(&reply(json!({"dtx": null}))).unwrap().dtx, "not a yes or no: as without the field");
        assert!(join_from(&reply(json!({"dtx": "false"}))).unwrap().dtx, "not a yes or no: as without the field");
        assert!(join_from(&reply(json!({}))).unwrap().red, "red is still read");
    }
}
