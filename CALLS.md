# Contacts and calls (2026-11-24)

Owner, 2026-11-24: «Should be cost free. Should be adressable to individual users, adding a contactbook
Feature with contacts who connected their Accounts. Then when i am in a room i can open adress book and
select connected contacts to call into the room», and for who sees whom: «Both accept».

This file is the contract between the server (data/lib.php, site/join.php, site/notify.php, data/fcm.php,
wss-front.mjs) and the three apps (the page, Android, the native Windows app). Nothing here costs money:
rings go over the channels that exist (Web Push, FCM, the join stream on :50443), talking uses the rooms.

## Who

Accounts only: individual logins that have chosen their password (person ids `p` + 8 hex) and the owner
(id `owner`, name = the owner username). Guests (name + room password) have no address book, can't call
and can't be called. A person who was given a link but never chose a password is not an account yet.

## Contacts: both accept

- A sends a request with B's exact account name (case does not matter). B sees it under Requests and
  accepts or declines. Accepted: connected both ways. Only connected contacts see each other's names.
- A request to a name without an account is stored and shown exactly like a real one ("Waiting for
  <name>", the name as A typed it), expires the same way and never reaches anyone: names can't be probed.
- If B had already asked A, A's request connects them at once.
- Declining removes the request on both sides. Removing a contact removes it on both sides. Nobody gets a
  message for either.
- B's devices get one note per request ("<A> wants to add you as a contact"), at most once a day per pair.
- Limits: 200 contacts and 20 open requests per account; requests expire after 30 days.
- Revoking a person removes their contacts, requests and calls.
- The owner sees all (owner, same day: «Owner sees all also»): the owner's address book holds every account
  (`pair: false` where they have not both accepted) and the owner can ring any of them. Everyone else still
  connects by both accepting; a person can ring the owner only once they are a pair.

## Calls: from a room, into that room

- The caller is in a room as their account (checked against LiveKit: a participant with
  attribute `person` = their id) and rings up to 11 connected contacts at once. Not into a full room.
- Rings last 30 s, on every device of the callee where calls are on: the Android app (FCM), browsers
  (Web Push) and the Windows apps (join stream). The first device to answer wins; the others stop.
- Answering lets the callee into that room without its password: the call is the invitation. Only an
  end-to-end encrypted room still needs its password, because its key comes from the password and never
  reaches the server (see "Answering an encrypted room").
- Decline: the caller's line for that person goes. No answer in 30 s: the line goes, the callee gets
  "Missed call from <name>". The caller can hang up while it rings: the callee gets "Missed call from <name>".
  (Until 2026-11-24 the caller saw "Declined" / "No answer" for a minute; the owner: «The account called is only
  visible while calling and if joined, not after call didnt come trhough».)
- Someone already in that room is not rung (state `here`).
- Limits: one ring at a time from the same caller to the same callee; 30 rings per caller per hour.

## API: join.php

Every request below carries the account: `"login": "<device login>"` or `"owner": true` (owner cookie).
Without a working one: 401 `{error: "login"}` (counts toward the address's failure limit, like any bad
login). Rate-limited addresses get 429 as everywhere in join.php.

### Contacts

    {"contacts": "list"}                     200 {contacts: [{id, name, since, pair}], incoming: [{id, name, t}],
                                                  outgoing: [{rid, name, t}]}
                                             pair false: the owner's view of an account he is not paired with
                                             (no Remove for it; since 0)
    {"contacts": "add", "name": "..."}       200 {state: "sent"} · 200 {state: "connected", id} (they had asked you)
                                             409 {error: "self"|"already"|"full"} · 400 {error: "name"}
    {"contacts": "accept", "id": "<id>"}     200 {state: "connected"} · 404 {error: "request"} · 409 {error: "full"}
    {"contacts": "decline", "id": "<id>"}    200 {}
    {"contacts": "cancel", "rid": "<rid>"}   200 {}   (your own open request)
    {"contacts": "remove", "id": "<id>"}     200 {}

Lists are sorted by name. `since` / `t` are Unix seconds.

### Calls

    {"call": "ring", "room": "<room id>", "to": ["<id>", ...]}
        200 {until, calls: [{id, to, name, state: "ringing"|"here"|"not_contact"}]}
        403 {error: "not_in_room"} · 404 {error: "room"} · 409 {error: "room_full"} · 429 {error: "too_many_calls"}
        503 {error: "unavailable"} (LiveKit could not be asked)
    {"call": "state", "ids": ["<id>", ...]}   the caller polls while it rings (every 2 s is fine):
        200 {calls: [{id, state: "ringing"|"answering"|"answered"|"declined"|"missed"|"cancelled"}]}
    {"call": "cancel", "id": "<id>"}          the caller hangs up while it rings: 200 {state}
    {"call": "incoming"}                      ringing calls for this account (an app opened from a ring,
                                              or reconnecting): 200 {calls: [{id, from, name, room_id, room, e2ee, until}]}
    {"call": "answer", "id": "<id>", "device": "...", "auth"?: "..."}
        200 the same reply as a join (url, token, room, room_id, room_name, e2ee, identity, name, person,
            red, grant, vapid) plus call: id. The app connects and reports "joined" to notify.php as after
            any join, so the others get their join note.
        401 {error: "auth", salt, iter} an encrypted room: see below · 404 {error: "room"} gone or closed
        409 {error: "over", state} answered elsewhere, declined, missed or hung up · 409 {error: "room_full"}
    {"call": "decline", "id": "<id>"}         200 {state: "declined"}

### Listening without joining

    {"listen": true, "device": "..."}         200 {grant, vapid}

A join proof for this account and device, as a join hands out (`grant`), for the join stream and for
notify.php when the device has not joined a room lately: an app that is logged in asks for it at start
and keeps the stream open, so calls reach it.

### Answering an encrypted room

The ring says `e2ee: true`. Answer first without `auth`: the server stops the other devices ringing, shows
the caller "answering", holds the call for 2 minutes and replies 401 `{error: "auth", salt, iter}` (not
counted as a failure). The app asks for the room's password, derives `auth` and the key exactly as for
joining that room, and sends answer again with `auth`. A wrong one counts like a wrong room password.

## Ringing: what each channel carries

### notify.php subscribe (new optional fields)

    {"action": "subscribe", "grant", "subscription"|"fcm", "joins"?: bool, "calls"?: bool, "caps"?: ["call"]}
    {"action": "update", "grant", "sid", "joins"?: bool, "calls"?: bool}     change them without resubscribing

`joins` (default true): join notes as before. `calls` (default true): rings for this account. Old
subscriptions have neither field and get both. `caps: ["call"]`: this app draws its own ring screen
(Android 2.18 and later); without it, an FCM install gets a ring as a plain notification like a join note.
A device can switch join notes off and keep calls, so the apps subscribe whenever the account is logged
in and calls are on, not only while join notes are on.

### Web Push (browsers; sw.js shows it)

    ring:  {type: "call", call, title: "<name> is calling you", body: "<room>", tag: "voice-room-call-<id>",
            url: "/#call=<id>", from, room, room_id, e2ee, until}
    over:  {type: "call_end", call, why: "missed"|"cancelled", title: "Missed call from <name>", body: "<room>",
            tag: "voice-room-call-<id>", url: "/", quiet: true}
    contact request: {type: "contact", title: "<name> wants to add you as a contact", body: "", tag: "voice-room-contact", url: "/#contacts"}

TTL 30 s for rings (a late ring is useless). An answered or declined call sends nothing to browsers (every
push there must show something); the page drops a stale ring when it opens (call "incoming").

### FCM (Android)

With `caps: ["call"]`: data only, priority high, TTL 30 s, all fields strings:

    {type: "call", call, caller, room, room_id, e2ee: "1"|"", until, title, body, tag}
    {type: "call_end", call, why: "answered"|"declined"|"missed"|"cancelled", title, body, tag}

The caller's name is `caller`, not `from`: FCM refuses the data key "from" (HTTP 400 "Invalid data payload key:
from"; also reserved: "notification", "message_type", keys starting with "google" or "gcm"). Android up to 2.18.1
reads `from`, so it rings with "Someone"; read `caller`, falling back to `from`.

`call_end` with answered/declined just stops the ring; missed/cancelled turn it into "Missed call from
<name>". Without caps: a notification like a join note (channel `joins`, sound), the missed note replaces
it by tag on the quiet channel `joins_quiet`.

### The join stream (wss-front.mjs /events, the Windows apps)

    event: call      data: {n, call, from, room, room_id, e2ee, until}
    event: call_end  data: {n, call, why}
    event: contact   data: {n, from}

Only to streams whose join proof belongs to that account. A stream that connects first gets the account's
calls that still ring (begun in the last 40 s, no call_end yet, before their until), so a ring that started a
moment earlier still rings; nothing else is sent again (an ended call or an old request would only ring or
notify twice). The apps
up to Windows 2.5.1 and native 0.5.5 act only on `event: join` and ignore these.

The page may hold the stream too (an open page then rings without notification permission, also inside
the Windows app 2.5.1, which has no Web Push): `/events` answers with `Access-Control-Allow-Origin` for the
site's own origin only (env FRONT_ORIGIN, default https://voice.entrosana.com) and `Vary: Origin`; an
EventSource without credentials, the join proof (a "listen" one) in its URL.

## What the apps do

- An address book ("Contacts"): the connected contacts; Requests (Accept / Decline); open requests
  (Waiting for <name>, Cancel); a name field to add someone. Only when logged in (account or owner).
- The number of Requests waiting (`incoming.length`) on the account name, owner included (owner, 2026-11-24: «also
  make a info number showing on account name if there is a contact request», then «Do the notification counter like
  telegram on the account name», then «i want it like this on the left outer corner»): a red counter on the account
  pill's top-left corner, half outside it, as a phone's app badge: #E53935, the number white and bold in the normal
  sans face, round for 1 to 9, a pill for "9+", none at 0; the menu keeps "Contacts (N new)". It follows the address book: asked again on a `contact` push or stream event, and in Android
  2.18.3 each time the app comes back to the front. Page and Android 2.18.3, native 0.6.3.
- In a room: "Call into this room" opens the contacts with tick boxes (people already in the room are
  shown as here, not tickable) and a Call button. Then a line per callee while it rings (Ringing…,
  Answering…) and once that person joined (Joined, for a minute); a call that didn't come through leaves no
  line. Hang up while any rings. Poll `call state` every 2 s while any rings.
- A ring: "<name> is calling you · <room>" with Answer and Decline, a ring sound for up to 30 s (the
  until time), also when the app sits in the background. Answering while in another room leaves that
  room first. A ring for a call that is over (call_end, or `incoming` no longer lists it) stops at once.
- A setting per device: "Calls ring here", on by default when logged in, in every app, and it can be switched
  off (owner, 2026-11-24, asked about Firebase at login: first «Add option to let calls ring», then «Standard is
  on for call switch»). On Android that means a logged-in phone registers with Firebase at login while the
  switch is on; switched off, nothing is registered for calls. Where it is: only where the account is changed
  (owner, 2026-11-24: «Locate it where indi accounts have their settings of profile management», «I said the
  switch should be only on the page where account is modified»): for an individual login under "Name and
  password"; for the owner on the owner page ("Your owner account" on the web, the top of the dashboard in the
  Android app from 2.18.1 and in the native app from 0.6.1). Nowhere under the join card.
- Ring sound: sounds/ring.wav, the same in all apps (site/ring.wav, Android res/raw/ring.wav). Since 2026-11-24
  ~22:28 (owner) Chopin's Waltz Op. 64 No. 2 (the più mosso line) played on the join pop (plopp-join.wav, resampled
  per note), 2.8 s, 44.1 kHz 16-bit mono, md5 4e449d2b…; made by ~/sygnif/media/audio/ring-classical/render.py
  (pops() → Chopin_64-2_pop_as_written). It replaced, three minutes after, a 3.2 s piano version of the same line
  (md5 4ed68a39…). The page asks for it as ring.wav?v=2; Android from 2.18.3. Until then a 2.4 s marimba phrase from
  sounds/make_ring.py, which would overwrite the Chopin file if it were run again.

## Storage

- voice-data/contacts.json (600): connected pairs (ids, since) and open requests (from, to or none, the
  name as typed, time).
- voice-data/state/calls.json: calls (from, to, room id, times, state); removed 10 minutes after they end.
  Ring counts per caller for the last hour.
- voice-data/state/ring.json: the last 50 stream events (account id, call id, names, room name).
- Join log: CONTACT and CALL lines with account ids, call id and room id (and the IP address, removed
  after 14 days like every IP there), never names.
