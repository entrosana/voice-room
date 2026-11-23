# Voice Room: handoff for a cloud session (2026-11-23, 12:50 CET)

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

### 1. «the owner backend is missing» (reported 12:40, not yet understood)

The owner's words: «you messed up version 2.16 owner room is missing», then «the owner backend ! $».
**First ask him what exactly he sees, on which device: a screenshot of the app's account menu and of the page
that opens.** What is known:

- **Most likely (not confirmed): the Android app is no longer signed in as owner.** Play Protect blocked 2.15
  on his phone; if he removed the app to install 2.16, the app lost its login. The account pill then says
  "Individual login", and the menu with "Owner dashboard" only appears once he logs in again there with the
  owner's name and password (`MainActivity.onAccount`).
- "Owner dashboard" in the Android app opens `https://voice.entrosana.com/owner` in the phone's **browser**
  (`MainActivity.onAccount` → `open()`), as it has since the first version (commit 347fab3). The browser has its
  own cookies: unless the owner signed in there, he gets the dashboard's sign-in form. Signing in there with the
  owner's name and password, or with his owner link, gives the dashboard.
- 2.16 (commit 0dedeef) changed no owner logic: FitLayout (the page drawn smaller so it fits), the room drop-down
  sized for that, updates and Autostart via the browser and settings, manifest without REQUEST_INSTALL_PACKAGES,
  `<queries>` and LiveKit's ScreenCaptureService. If the account pill or its menu is cut off or misplaced on his
  phone since 2.16, FitLayout is the suspect (the pill sits in the page column it scales).
- Server side, checked read-only by the e14 session: the dashboard (`site/switch.php`) got a JSON mode for the
  native app at 11:28 (commit 68c24a1). It acts only on requests with the header `X-Voice-Room-App`; on the
  bench the page was byte-identical with and without it, signed in and out. Since then the site's error log has
  no PHP error, `/owner` answered 200 with 7,233 bytes three times at 12:31–12:32 (most likely him, signed in),
  and both owner rooms (Public, Cryptopolis) are intact (the room file unchanged since 2026-11-17 21:35).
- If the web dashboard itself turns out broken: the file before 68c24a1 is `git show 2881b95:site/switch.php`
  (identical to the live file before the change). Putting it back is a deploy: only on e14, only on his word.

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
