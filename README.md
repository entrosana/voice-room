# Voice Room — voice.entrosana.com

Password-gated LiveKit voice room, reachable from anywhere (no tailnet needed),
hosted on an Infomaniak VPS Lite in Switzerland (`ssh voicehost`) since 2026-11-24.
Built 2026-11-08 on Metanet shared hosting (hercules); sections that describe Metanet
below are that history. The own SFU's backend word is `infomaniak` (`metanet` still reads as it).

- **Link for guests:** https://voice.entrosana.com → name + room password → talk.
- **Password:** `voice-room password` (vault `sygnif/voice-room/VOICE_ROOM_PASSWORD`).
- **Design:** entrosana.com palette and grain ground; only a quiet
  "provided by [spiral] entrosana" credit. English only, whatever the browser language.

## How a join works

```
browser ──https──▶ voice.entrosana.com:443   Plesk vhost (Let's Encrypt via Plesk)
                    index.php   page + strict CSP
                    join.php    password check (bcrypt), 8 failures / 15 min / IP → 429,
                                returns a 10-min LiveKit token: this room, microphone only
browser ──wss───▶ voice.entrosana.com:50443  wss-front.mjs (Node 22, TLS) → 127.0.0.1:41785/rtc only
browser ──ICE/TCP▶ 80.74.156.66:50742         livekit-server 1.13.6 (media)
```

Why the odd ports (all measured 2026-11-08 from e14):

- Metanet drops **inbound UDP** on every port tried; e14's own UDP works, so it is
  their firewall. Inbound TCP is open only in the FTP passive range
  (50000–51000 answered; 49500, 52000 and the rest did not). Media therefore runs
  as ICE over TCP on 50742; UDP 50742 is configured too but did not get selected.
- Plesk's nginx strips the WebSocket `Upgrade` (plain `/rtc/validate` reached
  LiveKit via `.htaccess [P]`, the upgrade came back 404), and this plan has no
  "additional nginx directives". So signaling has its own TLS port, 50443.
- Plesk's nginx answers `/.well-known/acme-challenge/` itself, so the 50443 cert
  comes from acme.sh on e14 via Cloudflare DNS-01.
- Ports 50443/50742 are not proxyable by Cloudflare, so the record is
  **DNS-only**: `voice.entrosana.com A 80.74.156.66` (CF record id
  `0be6bfde49f14de80b3733f613044743`, zone entrosana.com).

## Who gets in (since 2026-11-08)

Two ways in, named so on every page (owner, 2026-11-09): **General login** =
name + room password (the public card); **Individual login** = name + own
password (the pill top right, personal links, and the owner).
"Tell me when someone joins" sits in its own card under the join card and
under the room (owner: choosable from outside the room). In a browser it is
greyed out with "Join the room once on this device, then switch this on."
until this device has a join proof from the last 30 days (what notify.php
requires); switching off always works. In the Windows app it is the tray's
setting and works without a join.
Logged out, the pill top right always offers the other way in: "Individual
login" on the general card, "General login" while the individual login or a
personal link's password card is open (app.js renderPill).

- **Public front door:** name + room password (`voice-room password`).
- **Personal links + own passwords (since 2026-11-09):** the owner creates a
  link per person on /owner (People) or with `voice-room person add <name>`
  (names are unique; only a hash of the key is stored in
  `~/voice-data/people.json`). The link is an invitation that works once: the
  person opens it (key in the `#fragment`, never logged), chooses their own
  password (any length and characters, only not empty, owner's wish; stored
  as bcrypt over SHA-256 so every character counts past bcrypt's 72 bytes),
  and the link is used up. From
  then on they log in with **name + password** via **Log in** in the top
  right corner, on any device. Each login is a random device token (hash in
  `logins`, at most 20 per person) with **no expiry**, owner's wish: "stored
  without limit, valid until removed manually". "Remember me" keeps it on the
  device (localStorage), otherwise until the tab/app closes (sessionStorage);
  Log out drops it on the server too.
  People manage themselves: on the password card they can change the name the
  owner gave; logged in, the name pill's **Name and password** changes name
  and/or password (current password required, counts toward the rate limit;
  a new password logs out their other devices, a name change does not; names
  stay unique). After a rename the dashboard shows "invited as <old name>".
  Forgot the password: **New link** button / `voice-room person newlink
  <name|id>` (old password and all logins stop working, same person id, so
  notifications and time spent stay). Remove someone: **Revoke** /
  `voice-room person revoke <name|id>`. Wrong logins count toward the same
  8-per-15-minutes limit per address as the room password.
  `join.php` API: `{setup, check}` / `{setup, newpw, name}` / `{user, password}` /
  `{account, password, name, newpw}` / `{login, device}` / `{logout}` (see the
  file header).
- Join tokens carry `person` and `device` attributes (for notifications).

## Apps

- **Installable web app** (desktop, Android, iPhone): `manifest.webmanifest`,
  `sw.js`, icons; Chrome/Edge/Android show "Install the app", iPhone uses
  Share > Add to Home Screen. Chromium reports no installability errors.
- **Android APK** (`android/`): Trusted Web Activity, package
  `com.entrosana.voiceroom`, opens the site fullscreen in Chrome. Signing key
  `android/keystore/voiceroom.jks` (password + base64 copy in the vault:
  `sygnif/voice-room/VOICE_APK_KEYSTORE_{PASS,B64}`; updates need this key).
  SHA-256 `DF:7F:15:E8:…:13:BF:C7` is published in
  `/.well-known/assetlinks.json` (without it the app shows an address bar).
  Build: toolchain `~/android-toolchain`, `gradle assembleRelease` with
  `VR_KEYSTORE`/`VR_KS_PASS` set; bump `versionCode` for updates.
- **Windows EXE** (`windows/`, 2.1 since 2026-11-09): Go, its own window with
  WebView2 (falls back to Edge/Chrome app mode), profile in
  `%LOCALAPPDATA%\VoiceRoom`; `build.sh` cross-compiles with icon and version.
  Unsigned, so SmartScreen warns on first start ("More info" > "Run anyway").
  **Tray + join notifications** (WebView2 has no Web Push): closing the window
  leaves the room if you are in it and keeps the app in the notification area;
  every 20 s it asks join.php `{peek: <join proof>}` who is in the room and shows
  a Windows notification (tray balloon = toast on Win 10/11) when someone
  joins, never while you are in the room, not for your own other devices,
  same person at most every 5 min. Tray menu: Open, notifications on/off,
  Start with Windows (HKCU Run, `--tray`), Quit. Settings in `tray.json` in
  the profile. join.php answers peek only for a join within 90 days, a guest
  only if the room password did not change since, a person only while not
  revoked; LiveKit is asked at most every 10 s (`state/peek.json`).
  The page hides its push switch when `window.voiceRoomTray` is set.
  Icon (2.1.1): the round Voice Room symbol, site/favicon.svg on a circle,
  embedded at 16-256 px from `assets/voice-room-round-*.png` (owner: "the left
  symbol from the first browser app version ... a circle not a square").
  **Version + updates (2.2):** in the app the page's "Get the app" line reads
  "Voice Room for Windows 2.2 · Check for updates" (initJS; the PWA install
  prompt is suppressed in there), and the tray menu shows the version and has
  Check for updates. `download/windows.json` = {version, exe, sha256, size},
  written only by `windows/publish.sh` (go test, build, upload EXE, then the
  manifest, verify). An update is downloaded next to the EXE, checked for size
  and SHA-256, the running EXE renamed to .old, the new one moved in and
  started with --after=<pid> (waits for the old one to quit); .old is deleted
  on the next start. Release: bump `version` in windows/logic.go and the
  file/product version in winres/winres.json, then run publish.sh.
  Pure logic in windows/logic.go is tested on Linux (`go test` in windows/).
  **In-room switch (2.3):** inside the app the room's "Tell me when someone
  joins" switch flips the tray's own setting (bound `voiceRoomNotify`:
  state/on/off, saved in tray.json), the same one as the tray menu item; the
  page re-reads it when the window gets focus. EXE 2.2 has no hook, so the
  page hides the row there.
  **2.3.1:** window title "Voice Room 2.3.1" (the version stays visible in the
  room). A second start finds the running window by class + title prefix
  (EnumWindows); if that one is older (title without a number = before 2.3.1)
  it gets WM_DESTROY and this start waits for it to exit, else the old window
  is brought up. Fixes an old copy in the tray swallowing a new download.
  **2.3.2:** the tray icon reports to its own hidden window (class
  VoiceRoomTray: clicks, TaskbarCreated), no longer through go-webview2's window;
  any click on the icon opens its menu (owner: "icon click does not do
  anything"), a notification click opens the window. A fresh log of the tray
  setup and clicks is written each start to %LOCALAPPDATA%\VoiceRoom\tray.log.
  The in-room switch shows no status line in the app (owner: "remove this").
  **2.3.3:** the join notification is just "<name> Joined" (owner: «nothing
  else»): balloon with an empty title and that one line (an empty text would
  remove the balloon); the same person at most once a minute, like the server.
  **2.4 (instant):** the server appends every announced join to
  `state/feed.json` (lib.php feed_add, called in notify_joined at the moment
  the pushes go out, last 50 kept); join.php `{feed: grant, after: n}` returns
  the joins after n (-1: just the current n). The app asks every 3 s and shows
  "<name> Joined" at once; peek every 20 s only feeds the icon's tooltip.
  **Then, same release (owner: «a trigger that just executes when someone
  joins»): push, no timer.** wss-front.mjs (Metanet, :50443) serves
  `GET /events?g=<grant>[&after=n]` as a text/event-stream: proof checked once
  per connection via join.php `feed`, streams closed hourly (re-check), pings
  every 25 s, the file voice-data/state/feed.json watched with inotify (+1 s
  watchFile as a net) and each new join written to every stream at once
  (measured locally: 19 ms from feed_add to the stream). Missed joins up to 2
  minutes old are replayed after `after`. The app holds the stream
  (listenJoins, 70 s silence = dead line, reconnect 5 s doubling to 1 min);
  only while it is down does it look at join.php `feed` every 30 s. Tooltip:
  peek once a minute.
  **2.4.1:** tray.log now records every join (show / skip with the reason)
  and whether Windows accepted each notification; the name goes in the title
  line with a blank body; no NIIF_RESPECT_QUIET_TIME; tray menu "Show a test
  notification" checks whether Windows shows the app's notifications at all.
  Rollback copy of 2.0: `~/voice-data/state/VoiceRoom-2.0.exe` on Metanet.
- Downloads: `https://voice.entrosana.com/download/VoiceRoom.{apk,exe}`.
  The page's "Get the app" line shows each app's current version, read live
  from `download/version.json` (Android, versionName) and `download/windows.json`
  (Windows), with `?v=<version>` on the links; .htaccess sends `Cache-Control:
  no-cache` for the two apps and both manifests.

## Rooms (since 2026-11-11)

Gianson 2026-11-11: «can you enable different chat rooms? can you enable the owner (me) to
create, close and set passwords for specific rooms. every user, also can have one private
voice room with a own password i can not access unless i have the pw».

- **Main room** (`main`, LiveKit room `voice-room`): as before; its password is the general
  login (`voice-room passwd`, or the dashboard's "Main room password", which makes the vault
  copy stale). Not closable.
- **Owner rooms** (`r` + 10 hex, LiveKit `room-<id>`): created on /owner → Rooms. Optional own
  password (sha256→bcrypt): needed by guests and individual logins, never by the owner. Without
  one, whoever may enter the main room may enter (guests type the main room password; the page
  says so). Rename, new password, remove password, Close (DeleteRoom = everyone out, hidden,
  joins 404), Open, Delete. Link `https://voice.entrosana.com/#r=<id>` preselects it.
- **Private rooms** (`x` + 10 hex, LiveKit `private-<id>`): one per individual login, made under
  the pill → "Your private room" (create, link, new password = everyone out, delete).
  End-to-end encrypted with LiveKit E2EE (`livekit-client.e2ee.worker.js` 2.22.2, same npm
  tarball as the UMD SDK, integrity-checked). The page derives
  `master = PBKDF2-SHA256(pw, "voice-room-private|"+salt, 310000)`, `auth = HMAC(master,"auth")`
  → join.php keeps `sha256("voice-room-private|"+auth)`, `key = HMAC(master,"e2ee")` → LiveKit
  `ExternalE2EEKeyProvider.setKey(key)`, never sent. Everyone needs the password, the owner too.
  Guests see one only via its link; logged-in people see all in the picker (count only for its
  own owner). Join log: `OK private room=<id> ip=…` without names; the dashboard shows only
  counts; usage counts their minutes without identities. Revoking a person deletes their room.
  The owner can delete one (Private rooms → Delete), not enter it.
- **State:** `~/voice-data/rooms.json` (`rooms_*` in lib.php), `state/rooms-now.json` (LiveKit
  ListRooms, cached 10 s). Notifications: owner rooms "<name> Joined · <room>", private rooms
  only to their owner's devices; the Windows feed carries `room` but 2.4.1 shows only the name.
- **Bench test 2026-11-11** (Docker LiveKit dev + the real PHP under `php -S`, separate
  Chromiums with 440/1000/1700 Hz fake mics): guests/individual/owner admission per room,
  decrypted audio both ways in a private room, a client joined with the server's own keys
  but no password got no audio (no decodable frames), a wrong key only decryption errors,
  closing a room removes people, a new private password disconnects everyone.

## Unique names (since 2026-11-11)

Gianson: «did you make sure that no room can be labeled twice the same name? same for usernames of
indiviual accounts or main room accesess». Rooms: no two owner rooms with the same name or the same
link name, never "Main room", never someone's private-room label ("<name>'s room"). Individual
logins: unique among themselves and against the owner's username (both directions: the dashboard
refuses an owner username an individual login has). Guests (general login, open and private rooms):
join.php answers 409 `name_login` for an individual login's or the owner's name and 409 `name_used`
for a name someone else in that room uses right now (the same browser, by device id, may rejoin).

## Join log: IP addresses for 14 days (since 2026-11-11)

Security fix Gianson approved 2026-11-11 (relayed by the Apps session, period not named; 14 days
as suggested, `IP_KEEP_DAYS` in lib.php): `ip_scrub()` turns `ip=<address>` into `ip=-` on lines
older than 14 days in `state/joins.log` and `joins.log.1`, at most once a day (stamp
`state/ip-scrub.stamp`), from `join_log()` and from the every-minute `admin.php sample` cron;
`admin.php ipscrub` forces it. Quoted names are left alone; the `ip=` field stays because
`recent_guests()` parses it. Names and times still go only with the 1 MB size rotation.

## Security checks (since 2026-11-11; SECURITY-HARDENING.md items 1 and 2)

- **Owner password: one cap for all addresses.** Wrong owner passwords (owner page and room page)
  are also counted for the owner account from every address together (`state/owner-fails.json`,
  lib.php `owner_pw_*`). After 20 within 24 h, signing in as owner with the password pauses, even
  with the right one (room page: 423 `owner_locked`). Devices already signed in stay signed in.
  Reopen: sign in with the owner link, "Reopen password sign-in" on the owner page, or
  `voice-room ownerunlock`. The per-address limit (8 per 15 min) is unchanged.
- **Telegram for every owner sign-in.** `voice-guard owner-watch` (e14, `voice-owner-watch.timer`,
  every 5 min) reads the new join-log lines over ssh and sends notify-gi lines for owner sign-ins
  (password on either page, owner link) and for the pause and its reopening. A burst of sign-ins
  becomes one line; a pause always gets its own. State: `~/.local/state/voice-room/owner-watch`
  (inode + offset; survives the 1 MB rotation).
- **Nothing secret reachable.** `voice-guard check` (or `voice-room check`) asks about 70
  secret-looking URLs (all must answer 404/403) and checks over ssh that `voice-data`, its `state/`
  and `livekit/tls` are 700, no file at the top of `voice-data` is readable by others, `keys.yaml`
  is 600, and no secret-looking file sits in the webroot. `voice-room deploy` runs it last and fails
  loudly on a finding; `voice-exposure-check.timer` runs it daily around 06:20 and sends a Telegram
  line only on a finding. Tested against planted problems on the bench: all caught.

## "Someone joined" notifications (since 2026-11-09)

- In the room: "Tell me when someone joins" (per device). On = browser
  permission + Web Push subscription; the server immediately sends "Notifications
  are on" as proof. iPhone: only inside the installed app (Home Screen).
- Trigger: right after connecting, the page POSTs `notify.php {action:"joined",
  grant}`; the server checks LiveKit that this identity is really in the room,
  then pushes "<name> joined the Voice Room / Now in the room: …" to every
  subscribed device except the joiner's own (same person or device) and people
  already inside; one announcement per person per 5 min.
- Crypto: payload encrypted per RFC 8291 (aes128gcm) to each device, VAPID
  ES256 per RFC 8292; verified against Python `cryptography` (decrypt + JWT
  signature). Key `~/voice-data/vapid.pem` (vault `sygnif/voice-room/VOICE_VAPID_PEM`).
  Subscriptions in `~/voice-data/subs.json`; only push-service hosts accepted
  (FCM, Mozilla, Apple, Windows). Grants from join.php: HMAC with `notify.secret`.
- Owner: `voice-room notify` (who has it on), `voice-room notify test`.
- Not verifiable headless (test browsers have no push service): first real
  test is a phone/PC turning the toggle on and getting "Notifications are on".

## Owner dashboard (since 2026-11-09)

- https://voice.entrosana.com/owner (also /switch). One-tap sign-in with the
  owner link (`voice-room ownerlink` makes a new one, old one stops; vault
  `sygnif/voice-room/VOICE_OWNER_LINK`) or the owner password ("Remember me").
  Since 2026-11-09 an owner sign-in has no time limit (owner's wish): the
  cookie value carries expiry 0 and the browser cookie (400 days, the browser
  maximum) is renewed on every visit to /owner or the room. It ends with
  **Sign out**, **Sign out on all devices** (new `~/voice-data/owner.epoch`, so
  every older owner cookie fails) or a new owner password. Password sign-in
  without "Remember me": until the browser closes, 12 h at most.
- **Your owner account** (dashboard, since 2026-11-09): change the owner
  username and/or password, confirmed with the current password (counts toward
  the lockout). With a username set (`~/voice-data/owner.user`), the password
  sign-in asks for it too, case-insensitive; empty = password alone. A new
  password signs out every other owner device (this one is re-issued), the
  owner link keeps working. Any length; stored as bcrypt over SHA-256, the
  CLI's plain bcrypt hashes still verify. The dashboard cannot reach the e14
  vault, so after a change there `sygnif/voice-room/VOICE_OWNER_PASSWORD` is stale.
- **One login (2026-11-09):** the owner's username + password also work under
  **Log in** on the room page (join.php `{user, password, remember}` tries the
  people first, then the owner). That signs the browser in as owner, the same
  cookie as the owner page: the owner joins as their username without the room
  password (join.php `{owner: true}`, attribute person=owner), the name pill
  links the Owner dashboard, and the room page recognises an owner signed in
  elsewhere (owner.php GET returns `{owner, name}`). Log out on either page
  ends both. The Log in card says: own login or forgotten password -> contact
  info@entrosana.com (owner's wording).
  Switching: the room page's name pill menu has **Owner dashboard** whenever
  the browser is signed in as owner (also next to a personal login); the
  dashboard has a **Back to the room** pill top right.
- Signing out (owner page: Sign out / Sign out on all devices; room page:
  Log out in the name pill) always lands on the public front door, name + room
  password (owner's wish, 2026-11-09).
- **Owner unmute (2026-11-09):** the owner can switch a microphone back on only
  if the owner switched it off and that mute still stands (owner.php
  "unmute", dashboard, room page). Owner mutes are kept in
  `~/voice-data/state/owner-muted.json` (identity + mic track sid) and dropped as
  soon as the person unmuted themselves, got a new microphone or left (pruned on
  every owner check, after mute changes in the room, and by the minute
  sampler). Someone who muted themselves stays in control. LiveKit must allow
  remote unmute: LiveKit Cloud project setting "Admins can remotely unmute
  tracks" (owner switches it on in the dashboard), self-hosted
  `livekit.yaml` room.enable_remote_unmute: true.
- Shows: who is in the room now (Mute / Remove), usage this month, media
  server switch, people (create / new link / revoke; password chosen or not,
  last in, time spent, notifications), and guests who used the room password
  in the last 30 days, one per line with visits and time spent. Time spent
  comes from the once-a-minute sample (`who` in the usage file, per join
  identity), counted since 2026-11-09; earlier visits show "not measured".
- Its forms are plain POSTs: the page must send `Referrer-Policy:
  same-origin`, because under `no-referrer` browsers send `Origin: null` with
  form POSTs and the origin check answered 403 to every button (fixed
  2026-11-09).
- Usage: LiveKit's usage API is paid-plan only, so a Metanet cron job
  (`admin.php sample`, every minute) counts participants per server:
  participant-minutes against the free plan's 5,000, a data estimate against
  50 GB, peak against 100; plus the Metanet SFU's CPU and memory. Exact cloud
  figures: cloud.livekit.io. CLI: `voice-room usage`.
- In the room, the signed-in owner gets Mute / Remove on every other person
  (`owner.php`, cookie-checked). Muted people can unmute themselves; removed
  people can rejoin unless their link is revoked or the password changes.

## Switching media servers (since 2026-11-08)

- **Web:** https://voice.entrosana.com/switch, signed in with the OWNER password
  (`pass sygnif/voice-room/VOICE_OWNER_PASSWORD`, rotate with `voice-room ownerpw`;
  not the room password). Shows the active server and who is in the room;
  refuses to switch while people are inside unless "switch even if people are
  in the room" is ticked, which disconnects them so they rejoin on the new one.
  Signed cookie, SameSite=Strict, no time limit with "Remember me" (see the
  owner dashboard notes above), same 8-tries lockout as the room.
- **CLI:** `voice-room backend`, `voice-room switch cloud|infomaniak [--force]`
  (same logic, `voice_switch()` in `data/lib.php`).
- Both servers' keys live in `~/voice-data/backends.php`; the active one is the
  word in `~/voice-data/backend` (missing = infomaniak; the old word metanet reads as infomaniak). `voice-room init` rewrites
  the keys from the vault without changing which one is active.
- Every switch is logged in the join log (`voice-room log`).

## LiveKit Cloud backend (prepared 2026-11-08)

- Project `voice-room` (`p_605crdr9jkx`), `wss://voice-room-c8p19u68.livekit.cloud`,
  free Build plan (5,000 participant-minutes and 50 GB per month, no region pinning).
  Keys came through `lk cloud auth` (device `metanet-voice-room`, CLI in
  `~/livekit/bin/lk` on Metanet); vault `sygnif/livekit-cloud/VOICE_{URL,API_KEY,API_SECRET}`.
  Checked 2026-11-08: ListRooms ok, token `/rtc/validate` 200.
- Switch: `voice-room switch cloud` (refuses while anyone is in the room;
  `--force` overrides). Back: `voice-room switch infomaniak`. Link and password
  stay the same; the page and password check stay on the VPS.
- On cloud: media over UDP with TURN on 443, RED on (join.php sends `red`),
  12-person cap via the token's `roomConfig`. Opus DTX follows join.php's `dtx`
  (audio plan 2026-11-25): false unless the backend's entry in backends.php has
  `'dtx' => true`; the page, Android from 2.20 and the Windows app from 0.6.8
  follow it, older apps keep DTX on. The Metanet SFU keeps running as
  fallback until removed; the e14 cert timer only matters for that backend.

## Security page (since 2026-11-11)

- https://voice.entrosana.com/security (`site/security.php` + `site/security.css`,
  no scripts): what protects the room, what is stored and for how long, who runs
  which part, what the owner can do, and the limits, in plain English (owner:
  «states the security protocol and server background honestly»). Linked under
  the credit on the room page ("Security and data", opens a new tab so it never
  ends a call).
- Every statement was checked on 2026-11-11 against the code and the live server
  (TLS on 443 and 50443: 1.0/1.1 refused, 1.2/1.3 accepted, every accepted
  cipher ECDHE; DNS-only record; headers; the files in ~/voice-data). The only
  live part is the active media server (reads ~/voice-data/backend).
  **When a fact changes (logging, retention, hashing, rate limit, providers,
  apps, end-to-end encryption), change the page too.**

## Owner commands (e14)

```
voice-room status | who | rooms | kick <identity|all> | log [n] | logs
voice-room password            # current password
voice-room passwd [--kick]     # new random password (--kick: throw everyone out too)
echo 'my own pw' | voice-room passwd -
voice-room deploy              # push page/PHP/front/config; then restart sfu|front if those changed
voice-room restart [sfu|front]
voice-room init                # rewrite ~/voice-data/config.php from the vault
```

Changing the password does not disconnect people already inside; use `--kick`.

## Where things live

| e14 `~/voice-room/` | VPS (Metanet until 2026-11-24) | |
|---|---|---|
| `site/*` | `~/voice.entrosana.com/` | webroot (page, join.php, SDK 2.22.2, font) |
| `data/lib.php`, `data/admin.php` | `~/voice-data/` (700) | + `config.php`, `password.hash`, `state/` (600) |
| `livekit.yaml`, `voice-ctl`, `wss-front.mjs` | `~/livekit/` | + `bin/livekit-server`, `keys.yaml` (600), `tls/` (600) |
| `push-cert.sh`, `tls/` | | acme.sh reloadcmd |

Vault: `sygnif/voice-room/LIVEKIT_VOICE_API_{KEY,SECRET}`, `sygnif/voice-room/VOICE_ROOM_PASSWORD`.
Logs on Metanet: `~/.sygnif/logs/livekit-voice{,-front}.out`, `livekit-voice-watch.log`,
join attempts `~/voice-data/state/joins.log` (`voice-room log`).

## Keeping it alive

- **Processes:** Metanet cron `* * * * * $HOME/livekit/voice-ctl watch` restarts
  `sfu` and `front` (tested: both back within 45 s). Off switch:
  `touch ~/run/livekit-voice.off` on Metanet. Never `pkill -f` over ssh there.
- **Page cert:** Plesk Let's Encrypt (subdomain id 1249), renews itself.
- **Signaling cert:** `voice-cert-renew.timer` (e14, daily ~04:37) runs
  `acme.sh --cron`; on renewal `push-cert.sh` copies it to Metanet and the front
  reloads within 30 s. Failure → `notify-gi`. The Cloudflare token is saved in
  `~/.acme.sh/data/voice.entrosana.com_ecc/` (dir 700). If e14 is down for weeks
  around the renewal window (next ~2027-01-08), wss on 50443 breaks when the cert
  expires (2027-02-06).

## Audio

- Each person picks their own mic quality in the room ("Your mic quality",
  remembered per device): Saver 24 kbit/s, Standard 48 (default), High 96. When
  LiveKit rates that person's link poor or lost it drops to the level's fallback
  (16 / 24 / 48) at once and returns after 15 s of good/excellent (`adapt()` in
  `site/app.js`). Measured 2026-11-08: 48.9 / 96.1 / 23.6 kbit/s sent, 48.3 while
  High was rated weak. Silence costs almost nothing (DTX).
- No RED: over TCP nothing is ever lost, so duplicates would only double traffic.
  Measured 2026-11-08: 48.6 kbit/s sent at the 48k cap, 23.8 at 24k, recovery
  after 15.0 s, 0 % concealed audio at either rate. The step-down was triggered
  by an injected quality report, not yet by a real congested link.
- Adaptation protects the speaker's upload only. Each listener receives every
  active speaker at that speaker's rate (the SFU does not transcode audio).
- Browser echo cancellation, noise suppression and auto gain are on.
- Volume above 50 % (up to twice as loud at 100 %) goes through the page's
  AudioContext and one limiter per context (`out()` in `site/app.js`: a
  DynamicsCompressorNode, -6 dB, no knee, ratio 20, 3 ms attack, 250 ms release,
  every gain in front of it × 0.675 against its makeup gain). The plops and the
  ring go through it too. Loud voices no longer clip there; the path gets 6 ms
  later. Measured 2026-11-25 on the bench: a voice arriving at -0.5 dBFS peak, at
  100 %, peaked at +4.5 dBFS with 261 clipped samples before, -1.0 dBFS and none
  after; quiet speech unchanged (within 0.02 dB). Android from 2.21 does the same
  before the loudspeaker (`PlayoutLimiter`, ceiling about -1 dBFS).
- Loudspeaker (since 2026-11-24, not live yet): in Options under the microphone,
  "Your loudspeaker", shown while you are in the room and the browser names two
  or more to the page (tested in Chromium only; Chrome and Edge do; a browser
  that keeps them to itself, as Safari and every browser on an iPhone, never
  shows the row). "Default" follows the system.
  The choice is remembered per device (`voice.out`) and taken again at the next
  join if it is plugged in; it carries the voices and, in Chrome and Edge, what
  goes through the page's own sound engine (the louder half of the volume row,
  the plops). `bench/keysout.js`.
- Keys in the room (since 2026-11-24, not live yet): M mutes and unmutes; while
  muted, the space bar talks for as long as it is held. Not while typing or in
  a list, not with Ctrl, Alt or the Windows/Command key. A button takes the
  space bar only while it is worked with the keyboard (Tab, Enter); right after
  a click with the mouse both keys work. The Mute button's `title` says it.
  A tick box (the list of who to call) counts as a button. `bench/keysout.js`
  (39 checks).
  The Android app has the same two keys for when a keyboard is attached (a
  tablet, a Chromebook): `MicKeys.kt`, taken in `MainActivity.dispatchKeyEvent`
  before the views get them, because Android gives the keyboard to some button
  by itself at the first key press after a touch. Written 2026-11-24 without an
  Android build: `MicKeysTest` (11 tests) runs on a plain JVM, and the new code
  in the activity was compiled against Android's own classes; building it and
  trying it with a keyboard are still to do. Its "Your microphone and
  loudspeaker" list has been the loudspeaker choice there all along (on a phone
  the microphone goes with the sound).
- Visualizer: a ring of 40 frequency bars around each avatar, fed only by that
  participant's own mic track (WebAudio analyser on the local mic or on the
  received track, into a zero-gain sink, so nothing plays twice). Muted = still,
  warm ring; reduced-motion users get the ring brightness only. Tested 2026-11-08:
  the speaker's ring lit 2693–4365 px, the muted one 0, on both screens and after
  swapping roles.
- Header logo (talking ring) goes live in the room: per band it follows the
  loudest unmuted voice, the core swells, the outer ring turns ~14°/s while
  someone talks; silence = resting ring; leaving restores the static logo
  (`drawLogo()` in `site/app.js`).

## Limits

- Audio over TCP: fine on normal links, can lag on lossy mobile links (no UDP).
- Networks that block outbound ports 50443/50742 (some work/school Wi-Fi) cannot
  join; mobile data works.
- Max 12 participants (`livekit.yaml room.max_participants`).
- A long-running listener on shared hosting is a grey zone; Metanet could change
  the firewall or kill it. A small VPS would be the clean home if this gets used a lot.
- The origin IP is now public via this DNS-only record (participants see it in
  ICE anyway).

## Remove it

1. Metanet: delete the `voice-ctl watch` cron line (backup `~/tmp/crontab.bak-20261108-voice`),
   `~/livekit/voice-ctl stop`.
2. Cloudflare: delete record `0be6bfde49f14de80b3733f613044743`.
3. Plesk: remove subdomain voice.entrosana.com (id 1249).
4. e14: `systemctl --user disable --now voice-cert-renew.timer`; optionally
   `~/.acme.sh/acme.sh --remove -d voice.entrosana.com --ecc`.
