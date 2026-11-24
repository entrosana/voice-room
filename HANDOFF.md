# Voice Room: handoff for a cloud session (2026-11-23, 13:15 CET)

Written by the e14 session "Voice Room Rust" on the owner's request («make handoff for cloud session»).
You read this from GitHub; you cannot reach the live server, the owner's devices, his Nextcloud or the vault.

## The project in one screen

- `site/` the web app at https://voice.entrosana.com (PHP + JS, on the Infomaniak VPS since 2026-11-24, Metanet before), `data/` its PHP library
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

**Decided by the owner (13:10): «for now web view».** Build the dashboard into the Android app as a WebView screen
that shows the real page, signed in with the app's own owner login. (Native screens on the site's JSON mode, as the
Rust client has them, stay possible later.)

How (suggested; adjust where the code says otherwise):
- A new activity (not exported), e.g. `OwnerActivity`, with one WebView, background `#1b1e24` so nothing flashes
  white. `MainActivity.onAccount`: `owner -> startActivity(Intent(this, OwnerActivity::class.java))` instead of
  `open(Site.BASE + "/owner")`.
- Before loading: the app's owner cookie `vr_owner` lives in `Cookies` (`Voice.kt`, an OkHttp `CookieJar`; add a
  small getter). Put it into `android.webkit.CookieManager` for `Site.BASE`
  (`"vr_owner=<value>; Path=/; Secure; HttpOnly"`, then `flush()`), then load `Site.BASE + "/owner"`. Use
  `Site.BASE`, not the live address: debug builds point it at the bench.
- Settings: JavaScript on (the page's `owner.js` makes end-to-end encrypted room passwords with WebCrypto and signs in
  owner links), no `addJavascriptInterface`, no file or content access, no extra windows.
- Navigation: stay inside for `Site.BASE + "/owner"` (its forms post there and redirect back); "Back to the room"
  and the redirects after "Sign out" (`/`, `/?out=all`) close the screen instead of loading the room page; any other
  address (e.g. the LiveKit dashboard link) opens in the phone's browser. The back key goes back in the WebView,
  then closes it.
- On close: read `vr_owner` back from `CookieManager`. A new value (a new owner password renews it) goes into
  `Cookies`. If it is gone (Sign out, Sign out on all devices), the app's owner login ends too, the same way
  `MainActivity.loggedOut()` does.
- No new permission is needed (INTERNET is there). Nothing that Play Protect reacts to (2.16's lesson): no
  JavaScript bridge, no downloads, no installs.
- `main` already holds 2.17-test (the Xperia test, not published, waiting for his result): build on top of it and
  agree the version name with him (e.g. 2.18-test).
- Cards and texts need no work: the screen shows the web dashboard (`site/switch.php`) as it is.

Building, signing and testing on the emulator happen on e14 (the signing key is not in git): push your work on a
branch of its own (e.g. `android-owner-webview`) when the owner agrees; an e14 session then builds a test APK for
him. Publishing only on his word.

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
