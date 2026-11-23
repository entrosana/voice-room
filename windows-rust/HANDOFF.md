# Voice Room native (Rust): handoff, 2026-11-23 (0.5.0)

A Voice Room client without any browser engine: LiveKit's Rust SDK with WebRTC compiled in, a window drawn
with egui, one Windows EXE cross-built on e14. It looks like the web app (voice.entrosana.com) and is meant
to replace the WebView2 Windows app later. Full history and test results: `RESULT.md`. Changes to LiveKit's
glue code: `VENDOR.md`. The site's side (the owner dashboard's data; the app's link on the room page):
`server/README.md`.

## If you are a cloud session (not on e14)

You have this branch: the code, the tests, the bench scripts, the docs, and the owner's findings quoted below.
You do **not** have what lives on e14, the owner's Linux machine: its toolchain (`~/rust-toolchain`), its docker
bench and the recorded speech `reactivity.js` used, Wine with the sound driver off, Nextcloud (where the owner's
packages and his PC's log are), the live server (Metanet, `ssh metanet`) and the password vault.

- Set up the tools with `tools/setup-toolchain.sh` (Linux build and tests) or `tools/setup-toolchain.sh windows`
  (Windows cross build: its first run downloads Microsoft's C runtime and SDK, i.e. accepts Microsoft's licence:
  ask the owner first). The first build also downloads LiveKit's prebuilt WebRTC from GitHub.
- You can: change the code, build for Linux, run `cargo test --bin voiceroom` (the sound tests run through
  WebRTC's own processing without any sound device), run the bench (below; without docker it takes a
  `livekit-server` binary in `LK_BIN`), and commit. Push when the owner says so.
- You cannot from here, and must not try: deploy or touch the live site, or join a live room. The Windows EXE,
  the Wine checks, the package and its upload stay with a session on e14 unless the owner allows the Windows
  build here; say so in your report.
- The window can be tested without a screen: `xvfb-run` (installed by the setup script) and `test/drive.sh`.

## Where things stand

- **Code:** version 0.5.0, in this folder. Written in a cloud session on 2026-11-23 on top of `native-rust`
  (b40cd80; `main` has moved on since, to f842140 on GitHub and further on e14: Android 2.14 to 2.17.1, the
  page's birds, `site/switch.php`; nothing of that touches `windows-rust/`), as commits on the session's branch
  `sygnif-agent/loving-cannon-jp5qxu`, pushed on the owner's word (2026-11-23) with a draft pull request against
  `native-rust`. Nothing of it is deployed anywhere, and no live room was joined.
- **What the owner has:** still 0.4.0: `Bridge/from-sygnif/voiceroom-0.4.0-windows-x64.zip` on Nextcloud (SHA-256
  `cf2e4e7ebce3e34393ad3d71b0bdb0a0931ccc67c798cdca7e5e68b194c7a22d`, EXE inside
  `0fcf75cc93fd85867eade6abc4ad2be194f2102592c06072661ba370ccab9084`). He unzips inside his Nextcloud folder, so
  the app's log syncs back: `Bridge/from-sygnif/voiceroom-0.4.0-windows-x64/voiceroom-native-log.txt`.
- **Live on the site:** the dashboard's data mode in `site/switch.php` (header `X-Voice-Room-App`), deployed
  2026-11-23 10:28:49 UTC on the owner's «Deploy it». It is **not committed on `main`**: the working tree of
  `~/voice-metanet` holds the live file; the file before it is in `archive/pre-dashdata-20261123-1128/`.
  `server/owner-app-data.py` reproduces the change.
- **On the room page:** not offered yet. His choice (2026-11-23): «as a second windows link beside it», so
  "Get the app: Android · Windows · Windows native 0.5.0". Prepared and tested on the bench, **not live**:
  `server/native-download.py` (the page shows the link only while `download/windows-native.json` is there)
  and `publish.sh` (uploads the EXE, writes that file). How it goes live, what to check and what he should
  know before: `server/README.md`, section 2.
- **His verdict on 0.4.0** (his Windows laptop, Intel Smart Sound microphone array), verbatim: «its not reactive
  enough. compare with web app. its more reactive than the rust version. also the birds dont work. only on
  xiamoi phone they happen». Before that: «the voice pattern should render equally to web app». During the work
  on 0.5.0: «i see from here that the ring still isnt 1:1 like the web app», and on the rings' pace
  «60 looks a second». On the version: «the endproduct of the tested rust app will be 0.5».

## What 0.5.0 is

The definition of done is `PARITY.md`: eleven lines, each with how it is checked and where it stands. What was
changed and measured: `RESULT.md`, section 0.5.0. The two problems of 0.4.0 and what became of them:

1. **Birds and your own ring on Windows.** His log said "echo cancellation Hardware": WebRTC took Windows' own
   echo canceller, which records at 16 kHz mono, so the app's hook got no 48 kHz sound. Fixed in
   `vendor/webrtc-sys/src/adm_proxy.cpp` (the device's own effects are never offered to WebRTC) and
   `src/app/audio.rs` (8, 16 and 32 kHz microphones are taken as they are). Proven on the bench with a real
   recording path on Linux, **not on Windows**.
2. **The rings moved less than the web app's.** They were updated only when a frame was drawn. Now a clock of
   their own (`src/app/levels.rs`), 60 looks a second, the sound read at the moment it is played. Measured
   against the page with the same speech: `PARITY.md`, line 1.

Beyond those two: the look to the pixel (layout, ground, shadows, letters), mic quality during a call, the room
without a microphone. All in `PARITY.md`.

## What e14 has to do for the 0.5.0 package

The cloud session did not build the Windows EXE (that needs Microsoft's SDK and Wine for the checks). The
owner's choice (2026-11-23): e14 builds it. On e14, from a worktree of this branch:

1. `source ~/rust-toolchain/env.sh && ./build.sh` (Linux and Windows release builds; `Cargo.lock` now has
   `vendor/epaint` beside `vendor/webrtc-sys`).
2. `cargo test --bin voiceroom` (23), then the Windows build of the tests under Wine (the commands under "Build").
3. The bench checks with the Linux build: `test/rusttest.js`, `test/layout.sh dark` and `light` with
   `test/paintcmp.py`, `test/ground.sh`, `test/calibri.sh`, `test/speakrow.sh`, `test/reactrun.sh`. **Not `test/micrun.sh` on e14**:
   it starts a sound server; it refuses where a real one runs, and e14's carries call audio.
4. The EXE under Wine, as for 0.4.0: the window is drawn, a join in the bench room with the test tone, Strong,
   the dashboard, quit from the icon's menu. New to look at: the window beside the page's picture
   (`VOICEROOM_SHOT`), and a join with `VOICEROOM_TEST_NO_MIC=1` (the red line and "Enable microphone").
5. Package as 0.4.0 was (`voiceroom-0.5.0-windows-x64.zip` with `README.txt`), Nextcloud, checksum compared
   after the upload. Ask the owner before anything goes to the live site; nothing in 0.5.0 needs it.
6. Only after his test on his PC, and each step on his word: the app's link on the room page
   (`server/README.md`, section 2: the security page's section, the page's three files, then `./publish.sh`).

## What to read in his next log (0.5.0 on his PC)

- `sound processing: echo cancellation Software, …` and no "built-in AEC" lines: Windows' 16 kHz canceller is out.
- `the microphone's sound comes from the sound engine at 48 kHz` (or "at 16 kHz" with a hands-free headset: fine
  too now), then `the microphone delivers sound`.
- At leaving: `rings: … looks a second, …`: near 60 looks, and how many of them a frame showed.
- If Calibri differs from its twin: `the system's font: heights [...] read as a browser reads them, [...]`.
- Then his eye: his own ring and the birds from his voice, the rings beside the page's, the look beside the page.

## Build

    tools/setup-toolchain.sh windows      # once, on a machine that is not e14
    source ~/rust-toolchain/env.sh        # Rust 1.100 + windows-msvc target, LLVM 21, cargo-xwin
    ./build.sh                            # Linux and Windows release builds into dist/ (+ SHA256SUMS.txt)
    cargo test --bin voiceroom            # unit tests (23)
    cargo xwin test --release --target x86_64-pc-windows-msvc --bin voiceroom --no-run
    ~/rust-toolchain/bin/wine-vr target/x86_64-pc-windows-msvc/release/build/voiceroom/*/out/voiceroom-*.exe   # e14's Wine

The first build downloads LiveKit's prebuilt WebRTC; `vendor/webrtc-sys` and `vendor/epaint` are compiled from
here (`[patch.crates-io]` in `Cargo.toml`, what was changed in them: `VENDOR.md`).

## Test (the bench only, never the live rooms)

- `test/bench/`: the bench's scripts (a throwaway LiveKit dev server, in docker `vr-rooms` or, with `LK_BIN`
  set to a `livekit-server` binary, without docker; plus the site's real PHP under `php -S` on :8790; needs PHP 8
  and Chrome via Playwright). `test/bench/setup.sh` (once),
  `python3 test/bench/make-tones.py`, then before each test run `test/prep.sh` (resets the fixture: main password `mainpass`, owner Boss / `ownerpass`,
  logins Anna / `annapw` and Ben / `benpw`, rooms Games `gamespw` and Lounge). `sync.sh` copies the site from
  this repository and the LiveKit browser SDK 2.22.2 (e14's copy, else fetched once from jsdelivr).
- The recorded speech `reactivity.js` used (`talk.wav`, 30 s, 48 kHz mono) is not in git: it is in a scratch folder
  on e14 that a reboot clears. Any speech recording works (`TALK=file.wav`).
- The scripts write their pictures and logs to `test/out/` (or `$OUT`); `NODE_PATH` must point at a
  `node_modules` with Playwright.
- Scripts: `rusttest.js` (console tool, 28 checks, incl. encryption both ways), `leakscan.js` + `sinescan.py`
  (no clean audio without the key), `drive.sh` (clicks and types in the real window on a virtual display, also the
  EXE under Wine), `reactrun.sh` (one run of `reactivity.js` + `compare.py`; `ringcmp.py` bar by bar: ring
  movement against the web app; `RATE=48000` puts the page's sound engine at the app's rate), `calib.html`,
  `nativecal.sh`, `calcmp.py` (ring drawing against the web's canvas), `layout.sh` (where the parts are, eight
  states, `layoutcmp.py`), `paintcmp.py` (how they are painted), `ground.sh` (the bare ground against a
  browser's), `speakrow.sh` (the lit row of a speaker), `calibri.sh` (Windows' font numbers), `micrun.sh` with `sound.sh` and `peer.js` (the real
  microphone path, containers only), `pagering.js`, `pagecmp.js`, `sse.py`.
- Test aids in the app (environment): `VOICEROOM_SITE`, `VOICEROOM_DATA`, `VOICEROOM_TEST_TONE=1` (no sound
  device at all), `VOICEROOM_AUTOJOIN`, `VOICEROOM_LOGIN`, `VOICEROOM_OPEN`, `VOICEROOM_SHOT` / `_SHOT_AT`,
  `VOICEROOM_SCALE`, `VOICEROOM_HEIGHT`, `VOICEROOM_RING_TEST`, `VOICEROOM_PLAYOUT_LOG`,
  `VOICEROOM_LEVELS_LOG=file`, `VOICEROOM_FRAME_LOG`, `VOICEROOM_EVENTS`, `VOICEROOM_NO_TRAY`, `VOICEROOM_MULTI`,
  `VOICEROOM_BOXES=file`, `VOICEROOM_GROUND_TEST`, `VOICEROOM_SENT_LOG`, `VOICEROOM_TEST_LINK`,
  `VOICEROOM_TEST_NO_MIC` (`src/app/main.rs` lists them).
- With `VOICEROOM_TEST_TONE=1` your own ring is fed by the tone, not by the capture hook. That is how problem 1
  stayed hidden in 0.4.0. `test/micrun.sh` runs the hook in a real call (a microphone fed from a file).
- `WINDIR=folder` with `Fonts/calibri.ttf` in it makes the Linux build take that file as the system's Calibri
  (`test/calibri.sh` does it with Calibri's numbers).

## Rules the owner set (still in force)

- The room is in use: ask before any deploy, restart, password change or test join on the live site. No
  automated test clients in live rooms. Never sign in as owner on the live site for a check (it alerts his phone).
- e14's sound server carries the SYGNIF call audio: never play or record test audio through sound devices on
  e14. Tests use the test tone; Wine runs without a sound driver (`~/rust-toolchain/bin/wine-vr*`).
- From a cloud session: never deploy, never touch the live site, never join a live room.
- Commit or push only when he asks. On e14, `~/voice-metanet` is shared with another session (uncommitted Android work,
  `site/security.php`): never `git add -A` there, never switch its branch; commit from a worktree, as this
  branch was.
- Secrets only in `pass`. Single-file deploys: rsync to a temporary name, compare md5, `php -l`, then `mv`;
  never pipe a file through `ssh -n`.

## Also open, and what the owner queued (2026-11-23)

1. **Updates from inside the apps** (next; nothing of it is in 0.5.0): his raw plan, refined, is `UPDATES.md`
   at the repository's top. In short: no new file on the site. Android since 2.16 lets the browser install the
   update, because Play Protect blocked 2.15, which installed it itself; the raw plan's "one tap" needs that
   permission back, so the plan sets the two ways side by side and recommends the order (stay, register with
   Google, then test). Windows: the updater goes into the Rust app, with a signed version file. From 2027
   Google wants the developer of an app from outside the store registered, or updates fail on certified
   phones: only the owner can register. And: «also make sure the updates will be synced automatically» (read
   as: the apps look by themselves, the publish scripts write the version files). His decisions (2026-11-23):
   Android stays with the browser's install; one tap is a task of its own («create task for one tap»), an
   unpublished test after the registration with Google.
2. **Android app, after that:** «it zoomes out when i open options. that shouldnt be. keep original view».
   Found once `main` had the code (2.16, `android/.../FitLayout.kt`): the page is drawn smaller whenever its
   column is taller than the screen, and open Options make it taller. The fix (the page's size is chosen as if
   Options were folded; open, the page scrolls) is one commit on top of GitHub's `main` (f842140), on the
   cloud session's local branch `android-options-keep-view`, with a unit test for the size rule. Not built:
   the Android SDK cannot be fetched there. Checked there: the rule's six tests run, and `FitLayout.kt`
   compiles against stand-ins for Android's classes. Building, the emulator and the phone are e14's and his.
   On his word (2026-11-23) the branch is pushed to GitHub under that name for e14 to take.
3. His answer on the window frame: Windows' title bar in the app's dark colour (Windows 11), or a frame the app
   draws itself.
4. Whether to commit the live `site/switch.php` on `main`.
5. The security page (the other session's) may want a line about the dashboard's data mode, and needs a
   section for this app before its link is shown (a proposal, sentence by sentence from the code:
   `server/README.md`).
6. The page's rings at 60 looks a second too, if the two are to have the same pace again (`PARITY.md`, last
   paragraph); the page's quicker whistle rule is not live yet.
7. A sound device unplugged in the middle of a call: the app does not move to another by itself as a browser
   does (the microphone list in Options is current; LiveKit's Rust layer offers no way to pick "the system's
   default" again, so this needs one more hook in `vendor/webrtc-sys`).
8. The app's log (`voiceroom-native-log.txt`) is added to at every start and has no upper limit: small, but
   worth a limit before many people have the app (with the updater's version).
9. Users of today's Windows app do not see the new link inside that app: it replaces the page's "Get the
   app" line with its own (`windows/main.go`). If they are to hear of the native app there, that app needs a
   new version; his to say.
