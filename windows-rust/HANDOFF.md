# Voice Room native (Rust): handoff, 2026-11-24 (0.6.2 from a cloud session, on top of e14's 0.6.0)

> **Newest (cloud session, 2026-11-24): 0.6.2**, on the session's branch `sygnif-agent/loving-cannon-jp5qxu`
> with a draft pull request against `native-rust`. The owner, asked what the apps still lack: «Do loudspeaker
> choice, loss protection, network restrictions, updates for native, keyboard shortcuts push to talk. Only
> this nothing else». What each became and how it was measured: `RESULT.md`, "0.6.2". **All of it is proven
> on the bench only.** The Windows-only parts (the icon's new menu entries, the keys for every window, the
> updater's wait and swap) are type-checked for Windows (`test/wincheck.sh`, needs only
> `rustup target add x86_64-pc-windows-msvc`) and have never run.
>
> **About the number.** It was written as 0.5.6 on top of 0.5.5. Meanwhile e14 published 0.6.0, contacts and
> calls (the entry "0.6.0" below), on `native-rust`; that is merged in here. For two hours this branch called
> itself 0.6.1, until the e14 session's transcript showed that it is building another 0.6.1 of its own (the
> ring in a room, the calls switch moved), not pushed when this was written. One number is one build (the
> owner's rule), so this branch says 0.6.2 now. **The number is not this branch's to fix: whoever builds and
> publishes it on e14 gives it the next free one**, and when e14's 0.6.1 reaches `native-rust` it has to be
> merged in here first (it will conflict again: the version, and most likely `session.rs` and `ui.rs`). What the merge
> touched of the calls: both ways into a room (the join card and an answered call) let a download of an
> update go first; the icon has two kinds of notes now (`Tray::note` for a call, `Tray::word` for what
> "Check for updates" found). After the merge, in the cloud session: it builds, `cargo test` 40 + 7, the
> Windows type-check, and the bench tests of 0.5.6 again. **`test/calls.js`, the calls' own test: 23 of 23**
> with the Linux release build, run once GitHub's `main` had the calls code (161ee08), against a bench that
> serves the page's branch (`main` plus the loudspeaker list and the keys). For it the bench's media server
> runs on the machine's own address (`LK_NODE_IP=<address> test/bench/setup.sh`; where a proxy is set, the
> address also goes into `NO_PROXY`): the test's browser has no microphone and then never reaches 127.0.0.1.
> Still e14's before 0.6.2 is published: the same test with the EXE under Wine, as for 0.6.0.
>
> **For e14, in this order:**
> 1. **Build it.** Two things are new to the Windows compiler: C++ in `vendor/webrtc-sys/src/voiceroom_hooks.cpp`
>    (an audio encoder that wraps WebRTC's own, `LossFloorEncoder`; one line in `peer_connection_factory.cpp`)
>    and the `windows-sys` part `Win32_UI_Input_KeyboardAndMouse`. If it does not compile, the error goes back
>    to the cloud session or is fixed there; nothing else in the build changed.
> 2. **The update key**, once, on the owner's word: `server/README.md`, "The update key". Without it 0.6.2
>    works as every version before (no updates from inside, the log says so in its first lines).
> 3. **The checks as for 0.6.0** (unit tests, `rusttest.js`, `leakscan.js` and `test/calls.js`, with the EXE
>    under Wine where 0.6.0 had them).
> 4. **On his PC, what to look at and what the log says** (`voiceroom-native-log.txt`):
>    - Loudspeaker: with a headset plugged in, Options has "Your loudspeaker"; picking one moves the others'
>      voices there at once; unplugged, the system's own takes over within 3 s. Log: `loudspeakers: A | B`,
>      `playing through the chosen loudspeaker, …`, `the chosen loudspeaker is gone: the system's own takes over`.
>      The join and leave plops and a call's ring stay on the system's own loudspeaker (Windows plays them).
>    - Keys in the window: M; muted, hold the space bar. Log: `microphone: muted (the button or a key)`,
>      `microphone: open (a key is held to talk)`, `microphone: muted (the key held to talk is up)`.
>    - Keys in every window: the icon's menu, "Microphone keys in every window". With one chosen and another
>      program in front, in a room: it mutes, or talks while held; after leaving the room the key is the other
>      programs' again. Log: `the key F8 for every window: Windows registered it` (or `refused it`, with a
>      notification), `icon menu: the key to …`.
>    - Updates (needs the key, and a second, higher version to offer): the line above the join card,
>      "Update", the restart. Log: every line that begins `updates:`.
>    - Lost packets: one line at each join, `lost packets: …`. On the Metanet server it must say `nothing
>      added`; `Opus carries a second copy…` only in an encrypted room while the site runs on LiveKit Cloud.
> 5. **The page's share** is the branch `web-speaker-keys` (from `main`; on GitHub since 2026-11-24 on the
>    owner's word, draft pull request 4 against `main`): the loudspeaker list and the keys M
>    and space bar in `site/index.php` and `site/app.js`, with `bench/keysout.js` (34 checks). Not live.
>    Until it is, the app has a loudspeaker row and keys the live page does not have.
>    The same branch carries the **Android app's keys** (the owner, then: «Also for the android version»): M and
>    the space bar with a keyboard attached (`android/.../MicKeys.kt`, `MainActivity`, `VoiceService`).
>    **Not built**: the cloud session cannot fetch the Android tools. Its 11 unit tests run on a plain JVM
>    and the activity's new block was compiled against Android's own classes; the first real build is
>    e14's, and no version number is set. The other four needed nothing on Android (pull request 4 says why).
>
> **Networks that block the room's ports** (work and school Wi-Fi that lets only 443 out). **Corrected
> 2026-11-24, after reading the security page's own words:** it calls the Metanet media server the reserve, so
> the rooms normally run on LiveKit Cloud, and what this section said before (written as if the Metanet
> server carried the rooms) was the wrong way round. As it stands, not looked at on the live site:
> - **On LiveKit Cloud (the normal case):** such a network gets into the rooms. The page is on 443 and
>   LiveKit Cloud is reached on 443, with its own relay for the sound. What it cannot reach is port 50443,
>   the join stream: there go the call rings and join notes for open pages and for the Windows apps
>   (Android has Firebase for them). Whether the page or this app rings a call some other way then, I did not
>   check. A way to close it, not tried: the stream on 443, through Cloudflare's proxy (a free plan's origin
>   rule may send a name on to port 50443; the certificate there must then carry that name) or through the
>   site's own web server (the README found that it hands plain requests on to a local program and only
>   drops WebSocket upgrades; a stream of events is a plain request, if the server in front does not hold it
>   back).
> - **While the site is switched to the reserve server:** such a network cannot get into rooms at all (ports
>   50443 and 50742 only; `README.md` on `main`, "Limits"). Then the choices are the switch back to LiveKit
>   Cloud, the reserve server on a small rented machine with 443 and UDP open, or Cloudflare's relay for the
>   sound (1,000 GB a month free, credentials for 48 hours at most, so join.php would have to hand them out
>   and all apps take them). None of it tried, none chosen.
> In the app, only the wait changed: one try and the page's sentence after 15 s, where it was a minute.


> **Newer than the sections below (e14, 2026-11-23 evening).** The app is on the room page: "Get the app:
> Android · Windows · Windows native", live since 18:10 (0.5.0) and now **0.5.4** (20:36), each on the owner's
> word. 0.5.1 is this branch's 886ee58, built on e14. Then, on e14:
> - **0.5.2: the microphone raw, as Chrome records it.** His 0.5.1 on his laptop still had no birds, while the
>   web app in Chrome had them. Cause, confirmed: with Windows' "audio enhancements" off for his Intel Smart
>   Sound microphone array, 0.5.1 had birds. That is the driver's own noise filter taking the whistle out.
>   Chrome asks for the raw stream (`AudioCategory_Communications` + `AUDCLNT_STREAMOPTIONS_RAW`); WebRTC's
>   Windows module never does. `vendor/webrtc-sys/src/voiceroom_raw_mic.cpp` + `adm_proxy.cpp` now record
>   raw whenever the device offers it, else the old way (`VENDOR.md`). His log says which, after joining and
>   at leaving. Not yet confirmed on his laptop.
> - **The logo's broken outer ring in rust** (`widgets::RUST`, #C26A48, from his swatch): the window's mark.
> - **0.5.3: the owner dashboard with titles only**, the general login list folded (`dash.rs`), as the page
>   (`site/switch.php` on main, live 20:22).
> - **0.5.4: the icon is the web app's**, unchanged (`assets/icon.py`): he had the amber dot taken away.
> - **0.5.5: room links** (gap analysis N5): a link pasted into the name field (or the login card), or given to
>   the EXE as an argument, is read as the page reads it (`session::room_token`) and sent as join.php's "want";
>   the room it means is chosen, a dead one says so. The chosen room is kept asked for (`Cmd::KeepRoom`), so an
>   unlisted or private room stays in the list, also after a restart. Not covered: a link given to a second
>   start while the app already runs (the first window just comes up).
> - **0.6.0 (2026-11-24, PUBLISHED 16:15 on the owner's «Yes», EXE sha256 23589ffd0ab62c19…c4ab5794, 41497088
>   bytes; zip in Nextcloud Bridge/from-sygnif/voiceroom-0.6.0-windows-x64.zip): contacts and calls.** Gate: unit 31
>   Linux + 31 under Wine, rusttest 28, leak test clean, test/calls.js 23 (Linux release) and 10 (this EXE under
>   Wine via test/voiceroom-gui-wine, CALLS_ONLY=answer). The owner: «adressable to individual
>   users, adding a contactbook Feature with contacts who connected their Accounts. Then when i am in a room i
>   can open adress book and select connected contacts to call into the room», «Both accept», then «Owner sees
>   all also» (his book lists every account, `Contact::pair` false where not both-accepted: no Remove). The contract is
>   main's `CALLS.md`; the server part (main: lib.php, join.php, notify.php, fcm.php, wss-front.mjs) must be live
>   before this app is published (an old join.php would take "contacts" for a join). In the app: "Contacts" in
>   the name menu (`ui::contacts_card`), "Call someone into this room" (`ui::call_section`, `Cmd::Ring`, polled
>   every 2 s in `in_room`), the ring card (`ui::ring_card`; `Cmd::Answer` leaves a room for the caller's via
>   `session::Via::Answer`, `engine::prepare_answer` for an encrypted room), the stream's `call`/`call_end`/
>   `contact` events (`watch.rs`, with a join proof of the account from join.php "listen"), the ring
>   (`sound::ring`, `assets/ring.wav` = main's `sounds/ring.wav`, looped outside a room, one gated plop in a room),
>   "Calls ring on this computer" (account.json "calls"). Bench: `test/calls.js` (23 checks, needs main's bench
>   with the calls code and its own plain-http wss-front.mjs), `cargo test` 31. Not tried: Windows' own balloon
>   and PlaySound loop (Linux builds play nothing), a real laptop.
> Checks for each: unit tests on Linux and under Wine, `rusttest.js` 28/28 and `leakscan.js` with the EXE
> under Wine. Build and publish from e14 only (`publish.sh`), each publish on his word.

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

- **Code:** version 0.5.1, in this folder (0.5.0 is what is live; what 0.5.1 changes: below). Written in a cloud session on 2026-11-23 on top of `native-rust`
  (b40cd80; `main` has moved on since, to f842140 on GitHub and further on e14: Android 2.14 to 2.17.1, the
  page's birds, `site/switch.php`; nothing of that touches `windows-rust/`), as commits on the session's branch
  `sygnif-agent/loving-cannon-jp5qxu`, pushed on the owner's word (2026-11-23) with a draft pull request against
  `native-rust`. The cloud session deployed nothing and joined no live room; 0.5.0 was built and published by
  the session on e14.
- **What the owner has:** 0.5.0 from the room page, tried on his PC the evening it went up. Its log lies beside
  the EXE he started (his Downloads folder, most likely), not in Nextcloud: **ask him for
  `voiceroom-native-log.txt`**, it was never seen. Before that, 0.4.0: `Bridge/from-sygnif/voiceroom-0.4.0-windows-x64.zip` on Nextcloud (SHA-256
  `cf2e4e7ebce3e34393ad3d71b0bdb0a0931ccc67c798cdca7e5e68b194c7a22d`, EXE inside
  `0fcf75cc93fd85867eade6abc4ad2be194f2102592c06072661ba370ccab9084`). He unzips inside his Nextcloud folder, so
  the app's log syncs back: `Bridge/from-sygnif/voiceroom-0.4.0-windows-x64/voiceroom-native-log.txt`.
- **Live on the site:** the dashboard's data mode in `site/switch.php` (header `X-Voice-Room-App`), deployed
  2026-11-23 10:28:49 UTC on the owner's «Deploy it». It is **not committed on `main`**: the working tree of
  `~/voice-metanet` holds the live file; the file before it is in `archive/pre-dashdata-20261123-1128/`.
  `server/owner-app-data.py` reproduces the change.
- **On the room page:** live since 2026-11-23, 18:10, on his «pub now» in the e14 session: "Get the app:
  Android 2.17.1 · Windows 2.5.1 · Windows native 0.5.0" (`download/VoiceRoomNative.exe`, 40,916,480 bytes,
  SHA-256 `abb8847b2aa9ca6c545c5250937189a492e2a8acf4c253252de5b45d6bd8cc6b`; `download/windows-native.json`;
  a section on the security page). The four page files changed for it (`index.php`, `style.css`, `.htaccess`,
  `security.php`) were not committed on e14 when this was written. Under Wine that EXE passed the 28 room
  checks and the leak test. How it was prepared and how to take the link off: `server/README.md`, section 2.
- **His verdict on 0.5.0** (his PC, 2026-11-23), verbatim: «seems to work but whistle = birds doesnt work»,
  «sound ring is still not same as web. doesnt react», «generally the reactive should be higher. the web still
  reacts way stronger on the sound. its should react the same».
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

## What 0.5.1 is

The answer to his verdict on 0.5.0: `RESULT.md`, section 0.5.1; `PARITY.md`, lines 4, 12 and 13. In short:

1. **The gain control is a browser's now.** The app's was a fixed 7 dB or so where a browser's follows the
   voice and adds up to 50 dB, so with a quiet microphone (a laptop's) the app's own ring stood at a third of
   the page's, and the others heard him as much quieter. Measured and fixed on the bench (`test/ownring.sh`);
   the change is in `vendor/webrtc-sys` (`VENDOR.md`).
2. **The noise filter's switch works.** Off and Standard were the same on a computer, and Strong ran two
   filters.
3. **Nothing leans on the sound arriving evenly any more** (the whistle test, the rings, their rise and fall).
   Whether his PC hands the sound over unevenly is not known; the log will say.
4. **The log says why**, at leaving a room: see "What to read in his next log".

Which of 1 to 3 it was on his PC is a reading of his words (1 fits them), not a finding: his 0.5.0 log never
reached the cloud session.

## What e14 has to do for the 0.5.1 package

The cloud session did not build the Windows EXE (that needs Microsoft's SDK and Wine for the checks). The
owner's choice (2026-11-23): e14 builds it. On e14, from a worktree of this branch:

1. `source ~/rust-toolchain/env.sh && ./build.sh` (Linux and Windows release builds; `Cargo.lock` now has
   `vendor/epaint` beside `vendor/webrtc-sys`). New C++ in 0.5.1, never compiled for Windows:
   `vendor/webrtc-sys/src/voiceroom_hooks.cpp` (the audio processing's builder and settings).
2. `cargo test --bin voiceroom` (27), then the Windows build of the tests under Wine (the commands under "Build").
3. The bench checks with the Linux build: `test/rusttest.js`, `test/layout.sh dark` and `light` with
   `test/paintcmp.py`, `test/ground.sh`, `test/calibri.sh`, `test/speakrow.sh`, `test/reactrun.sh`. **Not
   `test/micrun.sh`, `test/whistlerun.sh` or `test/ownring.sh` on e14**: they start a sound server; it refuses
   where a real one runs, and e14's carries call audio. They ran in the cloud session (`RESULT.md`).
4. The EXE under Wine, as for 0.4.0: the window is drawn, a join in the bench room with the test tone, Strong,
   the dashboard, quit from the icon's menu. New to look at: the window beside the page's picture
   (`VOICEROOM_SHOT`), and a join with `VOICEROOM_TEST_NO_MIC=1` (the red line and "Enable microphone").
5. Package as 0.5.0 was (`voiceroom-0.5.1-windows-x64.zip` with `README.txt`), Nextcloud, checksum compared
   after the upload. Ask the owner before anything goes to the live site.
6. On his word: `./publish.sh --dry`, then `./publish.sh`. The page's side is live already; publishing puts
   the 0.5.1 EXE in the old one's place and writes `download/windows-native.json`, and the page's link then
   reads "Windows native 0.5.1". The app has no updater: he fetches it from the page again.

## What to read in his next log (0.5.1 on his PC)

- `sound processing: echo cancellation Software, …; in the sound engine: the browser's gain control (adaptive)
  on, the fixed one off, noise filter on` (or `off`, with Off and Strong): Windows' 16 kHz canceller is out and
  the microphone is processed as a browser does it. A line `the microphone's processing was put back to a
  browser's` once or twice after joining is the voice engine's own settings being undone, as meant.
- `the microphone's sound comes from the sound engine at 48 kHz` (or "at 16 kHz" with a hands-free headset: fine
  too now), then `the microphone delivers sound`.
- At leaving: `rings: … looks a second, …`: near 60 looks, and how many of them a frame showed. Then, new in
  0.5.1 and what answers «doesnt react» and «whistle = birds doesnt work»:
  - `your ring: the microphone's sound in N looks, only its loudness in M, muted in K; its highest average X`:
    N must be nearly all of them, and X near 0.4 to 0.6 for a voice (the bench: 0.40 on average at any
    microphone level). A small X with a large N means the microphone's sound is faint all the same.
  - `whistle test on your microphone: N looks (… skipped as silence, … without new sound), T with a whistle's
    tone, W whistles …; the closest look: P % of the sound at F Hz, L dB`: if he whistled and W is 0, P and L
    say why (a whistle needs 92 % and -62 dB): a low P means something else is in the sound (a fan, the
    device's own noise filter chewing on the whistle), a low L that it is too faint.
  - `your microphone's sound arrived in N pieces: B of them at once with the one before, H after a hole of
    more than 25 ms, the longest pause P ms`, and the same for `the others'`: on the bench B is a few of a
    hundred. A B near N means his PC hands the sound over in bunches (0.5.1 copes; 0.5.0 did not).
- If Calibri differs from its twin: `the system's font: heights [...] read as a browser reads them, [...]`.
- Then his eye: his own ring and the birds from his voice, the rings beside the page's, the look beside the page.

## Build

    tools/setup-toolchain.sh windows      # once, on a machine that is not e14
    source ~/rust-toolchain/env.sh        # Rust 1.100 + windows-msvc target, LLVM 21, cargo-xwin
    ./build.sh                            # Linux and Windows release builds into dist/ (+ SHA256SUMS.txt)
    cargo test --bin voiceroom            # unit tests (27)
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
  microphone path, containers only), `whistlerun.sh` with `make-whistle.py` (a whistle through that path, each
  noise filter), `ownring.sh` with `ownring.js` and `ownringcmp.py` (your own ring, page against app, at three
  microphone levels: the gain control), `pagering.js`, `pagecmp.js`, `sse.py`.
- Test aids in the app (environment): `VOICEROOM_SITE`, `VOICEROOM_DATA`, `VOICEROOM_TEST_TONE=1` (no sound
  device at all), `VOICEROOM_AUTOJOIN`, `VOICEROOM_LOGIN`, `VOICEROOM_OPEN`, `VOICEROOM_SHOT` / `_SHOT_AT`,
  `VOICEROOM_SCALE`, `VOICEROOM_HEIGHT`, `VOICEROOM_RING_TEST`, `VOICEROOM_PLAYOUT_LOG`,
  `VOICEROOM_LEVELS_LOG=file`, `VOICEROOM_FRAME_LOG`, `VOICEROOM_EVENTS`, `VOICEROOM_NO_TRAY`, `VOICEROOM_MULTI`,
  `VOICEROOM_BOXES=file`, `VOICEROOM_GROUND_TEST`, `VOICEROOM_SENT_LOG`, `VOICEROOM_TEST_LINK`,
  `VOICEROOM_TEST_NO_MIC`, `VOICEROOM_WHISTLE_LOG`, `VOICEROOM_TEST_BUNCH` (`src/app/main.rs` lists them).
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

1. **Updates from inside the apps** (the Rust app's are built in 0.6.2 and wait for a key, see the top of this
   file; Android as below): his raw plan, refined, is `UPDATES.md` at the repository's top. In short: no new file on the site. Android since 2.16 lets the browser install the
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
7. A microphone unplugged in the middle of a call: the app does not move to another by itself as a browser
   does (the microphone list in Options is current; LiveKit's Rust layer offers no way to pick "the system's
   default" again, so this needs one more hook in `vendor/webrtc-sys`). A chosen loudspeaker that is unplugged
   does give way to the system's own since 0.6.2.
8. The app's log (`voiceroom-native-log.txt`) is added to at every start and has no upper limit: small, but
   worth a limit before many people have the app (with the updater's version).
9. Users of today's Windows app do not see the new link inside that app: it replaces the page's "Get the
   app" line with its own (`windows/main.go`). If they are to hear of the native app there, that app needs a
   new version; his to say.
