# Voice Room native (Rust): handoff, 2026-11-23

A Voice Room client without any browser engine: LiveKit's Rust SDK with WebRTC compiled in, a window drawn
with egui, one Windows EXE cross-built on e14. It looks like the web app (voice.entrosana.com) and is meant
to replace the WebView2 Windows app later. Full history and test results: `RESULT.md`. Changes to LiveKit's
glue code: `VENDOR.md`. The site's side of the owner dashboard: `server/README.md`.

## If you are a cloud session (not on e14)

You have this branch: the code, the tests, the bench scripts, the docs, and the owner's findings quoted below.
You do **not** have what lives on e14, the owner's Linux machine: its toolchain (`~/rust-toolchain`), its docker
bench and the recorded speech `reactivity.js` used, Wine with the sound driver off, Nextcloud (where the owner's
packages and his PC's log are), the live server (Metanet, `ssh metanet`) and the password vault.

- Set up the tools with `tools/setup-toolchain.sh` (Linux build and tests) or `tools/setup-toolchain.sh windows`
  (Windows cross build: its first run downloads Microsoft's C runtime and SDK, i.e. accepts Microsoft's licence:
  ask the owner first). The first build also downloads LiveKit's prebuilt WebRTC from GitHub.
- You can: write both fixes below, build for Linux, run `cargo test --bin voiceroom` (the sound tests run through
  WebRTC's own processing without any sound device), and commit to `native-rust`. Push when the owner says so.
- You cannot from here, and must not try: deploy or touch the live site, or join a live room. The bench needs
  docker and Chrome (Playwright); if the container has neither, leave the bench runs, the Wine checks, the
  Windows package and its upload to a session on e14, and say so in your report.
- The window can be tested without a screen: `xvfb-run` (installed by the setup script) and `test/drive.sh`.

## Where things stand

- **Code:** this folder, on branch `native-rust` of github.com/entrosana/voice-room (pushed 2026-11-23, based
  on `origin/main` 2881b95). Version 0.4.0, plus two test aids added after the 0.4.0 package
  (`VOICEROOM_LEVELS_LOG`, `VOICEROOM_FRAME_LOG`, see below).
- **What the owner has:** `Bridge/from-sygnif/voiceroom-0.4.0-windows-x64.zip` on Nextcloud (SHA-256
  `cf2e4e7ebce3e34393ad3d71b0bdb0a0931ccc67c798cdca7e5e68b194c7a22d`, EXE inside
  `0fcf75cc93fd85867eade6abc4ad2be194f2102592c06072661ba370ccab9084`). He unzips inside his Nextcloud folder, so
  the app's log syncs back: `Bridge/from-sygnif/voiceroom-0.4.0-windows-x64/voiceroom-native-log.txt`.
- **Live on the site:** the dashboard's data mode in `site/switch.php` (header `X-Voice-Room-App`), deployed
  2026-11-23 10:28:49 UTC on the owner's «Deploy it». It is **not committed on `main`**: the working tree of
  `~/voice-metanet` holds the live file; the file before it is in `archive/pre-dashdata-20261123-1128/`.
  `server/owner-app-data.py` reproduces the change.
- **His verdict on 0.4.0** (his Windows laptop, Intel Smart Sound microphone array), verbatim: «its not reactive
  enough. compare with web app. its more reactive than the rust version. also the birds dont work. only on
  xiamoi phone they happen». Before that: «the voice pattern should render equally to web app».

Two problems are open. Both causes are found; neither fix is written yet.

## 1. Birds and your own ring on Windows: the microphone runs at 16 kHz

**Evidence, his log** (0.4.0, three joins, the same each time):

    sound processing: echo cancellation Hardware, gain control Software, noise suppression Software
    (audio_device_core_win.cc:2350): Playout must be started before recording when using the built-in AEC
    (audio_device_core_win.cc:3358): Attempt to set Windows AEC with recording already initialized

**Cause.** WebRTC's voice engine switches to the device's built-in echo canceller whenever
`BuiltInAECIsAvailable()` is true and echo cancellation is asked for, and turns its own software canceller off.
On Windows that is the Voice Capture DMO, which records 16 kHz mono (WebRTC's `audio_device_core_win`). LiveKit's
`configure_audio_processing` (with `prefer_hardware_processing` false) switches it off before the join, but the
voice engine switches it on again when the track is published; the "already initialized" lines are the later
attempts. (`active_aec_type()` only reports that a hardware canceller is *available*, not that it is used.)

**Consequences.**
- WebRTC's audio processing, and with it the app's capture hook (`src/app/audio.rs`), runs at 16 kHz. The hook
  only takes 48 kHz pieces, so no samples of your own microphone reach the app: your own ring falls back to
  loudness only (`Meter::own` in `ui.rs`), your own whistles never reach the bird test, and Strong noise
  suppression is not applied (with Strong on it would log "needs 48 kHz from the sound engine").
- The others hear the app at 16 kHz (8 kHz of audio bandwidth). Chrome never uses that DMO: the web app sends 48 kHz.
- Not known: whether birds for *other* people work on his PC (on the bench they do, Linux and the EXE under Wine).

**Fix (planned).**
1. `vendor/webrtc-sys/src/adm_proxy.cpp`: `BuiltInAECIsAvailable`, `BuiltInAGCIsAvailable`,
   `BuiltInNSIsAvailable` return false and `EnableBuiltIn*(true)` returns -1, so WebRTC keeps its software AEC3,
   as Chrome does, and records at the device's own rate. Add the change to `VENDOR.md`. His next log should
   then say "echo cancellation Software" and have no "built-in AEC" lines.
2. `src/app/audio.rs`: accept 8, 16 and 32 kHz pieces too (Bluetooth headsets in hands-free mode record at
   16 kHz): a small polyphase resampler to 48 kHz for the own-sound tail and around RNNoise (up, denoise, down);
   log the rate once. Unit test like `the_hook_runs_inside_webrtc`, with the stand-alone APM at 16000 Hz.

## 2. The rings move less than the web app's: they update only when a frame is drawn

**Measurement** (`test/reactivity.js` and `test/compare.py`, bench, Linux release build under Xvfb): a browser
"talker" plays recorded speech as its microphone; the web app (browser) and the native app listen in the same
room and log every update of the talker's ring.

| | updates in the window | interval median / p90 | level mean / sd | change per second |
|---|---|---|---|---|
| web app | 574 | 34.0 / 53.0 ms | 0.524 / 0.141 | 0.836 |
| native 0.4.0 | 189 | 110.0 / 152.0 ms | 0.598 / 0.112 | 0.317 |

Same movement otherwise: correlation 0.782 (best with the native series 90 ms earlier). `VOICEROOM_FRAME_LOG=1`
in the same run: 8 to 10 frames a second, 34 to 50 ms of work per frame on average, up to 89 ms.

**Cause.** `levels()` in `ui.rs` runs inside drawing, and a frame is only asked for 33 ms after the previous one
(`request_repaint_after(33 ms)`), so the update rate is 33 ms plus the frame's own time (plus, on Windows, the
wait for the screen's refresh). On the bench a frame costs 35 to 50 ms in Mesa's software OpenGL, hence ~9 updates
a second. On his GPU a frame is surely cheaper, so the gap is smaller there, but the cadence stays tied to
drawing and uneven. Not measured on Windows.

**Fix (planned).**
1. Compute the meters (and the whistle test) on their own 30 Hz clock, independent of drawing: e.g. a
   `tokio::time::interval` of 33.3 ms in the room thread, results in shared state the window only draws.
2. While in a room, ask for frames continuously (`ctx.request_repaint()`; vsync paces it, as rAF does for the page).
3. Find what makes a frame cost 35 to 50 ms on the bench: switch parts off one by one (the full-window grain
   texture, the three background glows, the row shadows, the ring glow: 4 capsules per bar, 40 bars per ring).
4. Rerun `test/reactivity.js`: the target is an interval median near 34 ms and a change per second near the
   web's.

Then version 0.4.1: build, unit tests (also the Windows test EXE under Wine), `test/rusttest.js`, the Wine checks,
package, Nextcloud, and ask him for the new log.

## Build

    tools/setup-toolchain.sh windows      # once, on a machine that is not e14
    source ~/rust-toolchain/env.sh        # Rust 1.100 + windows-msvc target, LLVM 21, cargo-xwin
    ./build.sh                            # Linux and Windows release builds into dist/ (+ SHA256SUMS.txt)
    cargo test --bin voiceroom            # unit tests (10)
    cargo xwin test --release --target x86_64-pc-windows-msvc --bin voiceroom --no-run
    ~/rust-toolchain/bin/wine-vr target/x86_64-pc-windows-msvc/release/build/voiceroom/*/out/voiceroom-*.exe   # e14's Wine

The first build downloads LiveKit's prebuilt WebRTC; `vendor/webrtc-sys` is compiled from here
(`[patch.crates-io]` in `Cargo.toml`).

## Test (the bench only, never the live rooms)

- `test/bench/`: the bench's scripts (a throwaway LiveKit dev server in docker `vr-rooms` plus the site's real PHP
  under `php -S` on :8790; needs docker, PHP 8 and Chrome via Playwright). `test/bench/setup.sh` (once),
  `python3 test/bench/make-tones.py`, then before each test run `test/prep.sh` (resets the fixture: main password `mainpass`, owner Boss / `ownerpass`,
  logins Anna / `annapw` and Ben / `benpw`, rooms Games `gamespw` and Lounge). `sync.sh` copies the site from
  this repository and the LiveKit browser SDK 2.22.2 (e14's copy, else fetched once from jsdelivr).
- The recorded speech `reactivity.js` used (`talk.wav`, 30 s, 48 kHz mono) is not in git: it is in a scratch folder
  on e14 that a reboot clears. Any speech recording works (`TALK=file.wav`).
- The scripts write their pictures and logs to `test/out/` (or `$OUT`); `NODE_PATH` must point at a
  `node_modules` with Playwright.
- Scripts: `rusttest.js` (console tool, 28 checks, incl. encryption both ways), `leakscan.js` + `sinescan.py`
  (no clean audio without the key), `drive.sh` (clicks and types in the real window on a virtual display, also the
  EXE under Wine), `reactivity.js` + `compare.py` (ring movement against the web app), `calib.html`,
  `nativecal.sh`, `calcmp.py` (ring drawing against the web's canvas), `pagering.js`, `pagecmp.js`, `sse.py`.
- Test aids in the app (environment): `VOICEROOM_SITE`, `VOICEROOM_DATA`, `VOICEROOM_TEST_TONE=1` (no sound
  device at all), `VOICEROOM_AUTOJOIN`, `VOICEROOM_LOGIN`, `VOICEROOM_OPEN`, `VOICEROOM_SHOT` / `_SHOT_AT`,
  `VOICEROOM_SCALE`, `VOICEROOM_HEIGHT`, `VOICEROOM_RING_TEST`, `VOICEROOM_PLAYOUT_LOG`,
  `VOICEROOM_LEVELS_LOG=file`, `VOICEROOM_FRAME_LOG`, `VOICEROOM_EVENTS`, `VOICEROOM_NO_TRAY`, `VOICEROOM_MULTI`
  (`src/app/main.rs` lists them).
- With `VOICEROOM_TEST_TONE=1` your own ring is fed by the tone, not by the capture hook: the bench never ran
  the hook in a real call. That is how problem 1 stayed hidden.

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

## Also open

- His answer on the window frame: Windows' title bar in the app's dark colour (Windows 11), or a frame the app
  draws itself.
- Whether to commit the live `site/switch.php` on `main`.
- The security page (the other session's) may want a line about the dashboard's data mode.
- Updates from inside the app.
