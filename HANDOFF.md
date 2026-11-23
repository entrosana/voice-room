# Voice Room: handoff for a cloud session (2026-11-23, 13:00 CET)

Written by the e14 session "Voice Room Rust" on the owner's request («make handoff for cloud session»).
You read this from GitHub; you cannot reach the live server, the owner's devices, his Nextcloud or the vault.

## The project in one screen

- `site/` the web app at https://voice.entrosana.com (PHP + JS, Metanet shared hosting), `data/` its PHP library
  and admin script (live in `~/voice-data` on the server), `voice-room` the owner's control script (e14 only).
- `android/` the Android app (Kotlin). Published 2.16 (versionCode 18) since 2026-11-23 11:48. On `main` the source
  is already 2.17-test (versionCode 19): a test build for the owner's Sony Xperia, sent to him, not published.
- `windows/` the current Windows app (Go + WebView2). `windows-rust/` the native Rust client lives on branch
  `native-rust`, with its own `windows-rust/HANDOFF.md`.
- Media: LiveKit Cloud (free plan, must stay free). Logins: the general login (room password), individual logins
  (personal links), the owner (name + password, cookie `vr_owner`; dashboard at `/owner` = `site/switch.php`).

## Open now

### 1. The owner dashboard inside the Android app (the owner's report, clarified 12:55)

The owner's words: «you messed up version 2.16 owner room is missing», «the owner backend ! $», then
**«from laptop its in the app. from android its not»**.

- On the laptop the dashboard is inside the app: the native Rust client draws it (since 0.4.0,
  `windows-rust/src/app/ui/dash.rs` on branch `native-rust`), and the WebView2 app shows the page in its window.
- In the Android app, "Owner dashboard" (account menu, only while signed in as owner) opens
  `https://voice.entrosana.com/owner` in the phone's **browser** (`MainActivity.onAccount` → `open()`), as it has
  since the first version (commit 347fab3). The browser has its own cookies, so it shows the sign-in form. So
  this is no code change in 2.16: the Android app never had the dashboard inside it. (If he reinstalled after Play
  Protect blocked 2.15, the app also lost its owner login: then the menu entry is gone until he logs in again.)
- Server side nothing is broken (checked read-only: no PHP errors since 11:28, `/owner` served, owner rooms intact).

**Wanted: the dashboard inside the Android app.** Two ways; ask the owner which:
- **(a) Native screens, as the Rust client does** (recommended: the same approach, no browser engine). The site
  hands the dashboard out as data since 2026-11-23 11:28: `GET /owner` with the header `X-Voice-Room-App: 1` and the
  owner cookie gives everything the page shows, in the page's own words; a `POST` of one of the page's forms, field
  for field (`action`, `id`, `room`, `identity`, `name`, `password`, ...), gives `{msg, err, link, name, relinked,
  out}`; 401 when the cookie no longer counts. Details: `site/switch.php` (`$app`) and
  `windows-rust/server/README.md`. The app already holds the owner cookie (`Cookies`, used for `owner.php`). For an
  end-to-end encrypted room the password is turned into salt + iter + auth on the device, as `site/owner.js` does
  (`Rooms.kt` has the same PBKDF2 for private rooms); the password itself is never sent.
- **(b) A WebView screen** that loads `/owner` with the app's owner cookie put into the WebView's cookie store:
  quicker, but a browser engine inside the app.

Cards and texts to match: the web page (`site/switch.php`) and `windows-rust/src/app/ui/dash.rs`. Building and
publishing the APK needs e14 (the signing key is not in git) and the owner's OK; give him a test build first.

### 2. Native Rust client: two fixes found, not written

See `windows-rust/HANDOFF.md` on branch `native-rust`: Windows' built-in echo canceller makes the microphone
16 kHz (no own ring, no birds for your own whistle), and the rings update only once per drawn frame.

### 3. Waiting on the owner

- Android 2.17-test on the Xperia: do birds come on the loudspeaker, and is there echo? (built by the session
  "Voice Room Bird"/"Voice Room Functions (fork)", which waits for his answer).
- Native client: the window frame (title bar in the app's dark colour, or a frame the app draws).

## Rules the owner set (in force)

- The room is in real use: ask before any deploy, restart, password change or test join on the live site; no
  automated test clients in live rooms. From a cloud session: never deploy, never touch the live site.
- Never sign in as owner on the live site for a check: every owner sign-in alerts his phone.
- Android: never publish without his OK. The signing key is not in git (`$VR_KEYSTORE`, `$VR_KS_PASS` on e14).
- Commit or push only when he asks. Secrets only in the vault, never in git. The security notes
  (GAP-ANALYSIS, EXTERNAL-SCAN-RESULTS, SECURITY-HARDENING, mic-ux) stay out of git: he chose so again today.
- Personal passwords have no length or character limits. LiveKit must stay on the free plan.
- On e14 the sound server carries call audio: never play test audio through its devices (e14 sessions only).
