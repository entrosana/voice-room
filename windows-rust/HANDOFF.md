# Voice Room native (Rust): handoff, 2026-11-25 (four of the five from a cloud session, stand-in number 0.7.0, on top of e14's 0.6.9)

> **Newest (cloud session, 2026-11-25): four of the five, stand-in number 0.7.0**, on the session's branch
> `sygnif-agent/loving-cannon-jp5qxu` with draft pull request 3 against `native-rust`. The owner, asked what
> the apps still lack: «Do loudspeaker choice, loss protection, network restrictions, updates for native,
> keyboard shortcuts push to talk. Only this nothing else». Here are the loudspeaker choice, the keys, the
> protection against lost packets and what an app can do about networks that block the room's ports. What
> each became and how it was measured: `RESULT.md`, "0.7.0". **All of it is proven on the bench only.** The
> Windows-only parts (the icon's new menu entries, the keys for every window) are type-checked for Windows
> (`test/wincheck.sh`, needs only `rustup target add x86_64-pc-windows-msvc`) and have never run.
>
> **The fifth, updates for native, is e14's own since 0.6.6.** This branch had an updater too (bench-proven,
> without a key). On 2026-11-25 e14 published 0.6.6 with one of its own, on the owner's word, with a real key
> and another signed text. One app cannot have two, and the one that is out there with its key counts: this
> branch's was taken out (10d4f98; what it was is in the history up to 9bc17eb and in `RESULT.md`). In e14's,
> read in the code and not changed: while the new version downloads, the app's outer loop waits for it
> (`update_run` is awaited where the commands are taken; still so in 0.6.9, which looks again before it
> downloads), so Join, Answer and Decline clicked meanwhile are acted on only when the download has ended,
> and on Windows a download that succeeds ends the app. Its test
> `test/update.js` was not run here: it signs with the bench's test key, whose private half is on e14 and not
> in the repository. Its unit tests run (they are among the 45 below).
>
> **About the number.** It was written as 0.5.6 on top of 0.5.5. Since then e14 published 0.6.0 to 0.6.9,
> ten versions in two days (the entries below); all are merged in here (`native-rust` at 0016701). This
> branch called itself 0.6.1 and then 0.6.2, and each time e14 published a version of its own under that
> number within hours. One number is one build (the owner's rule), and a number one step ahead does not stay
> free. So the stand-in is 0.7.0 now, out of the way of e14's 0.6.x, and it is still only a stand-in:
> **whoever builds and publishes this on e14 gives it its number.** Every later release on `native-rust`
> conflicts here in the version line of `Cargo.toml` and `Cargo.lock` (keep this branch's while it is the
> higher one) and is merged in again. Beyond that line, so far: 0.6.6 collided with this branch's updater in
> seven files (taken out first, above); 0.6.8 changed how the microphone is published in the very place where
> this branch adds Opus's second copy (`engine::publish_options`, `start_mic`, the console tool): both stay,
> DTX as e14 has it and `loss_floor` called beside it.
>
> **After the merge of 0.6.9**, in the cloud session: it builds, `cargo test` 45 + 9, the Windows
> type-check, **`test/calls.js` 45 of 45** (with e14's new part that clicks through the Remove dialog) with
> the Linux release build, and the bench tests of the four again (`keysrun.sh`, `blockedrun.sh`,
> `outrun.sh`, `micrun.sh`, `whistlerun.sh` all pass; `ownring.sh` largest difference 0.007; `rusttest.js`
> 28 of 28), against the page of `main` at c88b7af with the page's share merged in. For `calls.js` the
> bench's media server runs on the machine's own address (`LK_NODE_IP=<address> test/bench/setup.sh`; where
> a proxy is set, the address also goes into `NO_PROXY`): the test's browser has no microphone and then
> never reaches 127.0.0.1. Both need the virtual display (`source test/drive.sh; xvfb`). Still e14's before
> this is published: the same tests with the EXE under Wine, as for 0.6.9. The measurements of the second
> copy (`RESULT.md`) were made while the app always sent with DTX; since 0.6.8 the site says whether, and
> says no. For what was measured, a talker's packets, that changes nothing: with DTX off packets also flow
> in silence, each with its copy, at the same bitrate. (`keysrun.sh` failed one step in two of three
> runs here, by its own doing: it gave the keyboard to another window before that window was on the screen, and X
> refused. It waits for the window now; five runs of five pass.)
>
> **`test/layout.sh` fails in one card, and not through this branch: the app and the page put the calls
> switch in different places.** In "Name and password" the app (since 0.6.1) has "Calls ring on this computer"
> on top, right under the heading. The page (live since 2026-11-24 21:22, on `main` since 23:00) has "Calls
> ring here" at the bottom: under Save, below a line and the small heading "On this device", with a sentence
> under it that says when calls ring, and Cancel after that. Measured, both looks: 87 of 99 parts within 1 px;
> the 12 are that card (its fields 42 px lower in the app, Cancel 92 px higher, the card 92 px shorter). Every
> other card is within 1 px, the loudspeaker row included. Which of the two is right is the owner's to say and
> e14's to change; `PARITY.md` line 6 is open in this one card until then. (This file said for an hour that
> the difference would go away once `main` was pushed. It was pushed, and the difference is the placement.)
>
> **The owner dashboard and the server's rename** (for the record; closed by 0.6.5). `main` renamed the own
> media server from `metanet` to `infomaniak` (9f8c740, live 2026-11-24 23:28), and with it the key of its
> figures in the dashboard's data. Up to 0.6.4 the app read `usage.metanet`: from 23:28 until 0.6.5 was
> published at 23:41, its block was headed "Metanet" and had no values (seen on the bench against `main` at
> c88b7af). `rusttest.js` and `test/calls.js` passed all the same: neither looks at that block.
>
> **Seen in the merge, not changed** (it is 0.6.1's, and e14's to decide): the ring in a room keeps the
> microphone silent only if it was open when the ring began. A microphone opened while the ring sounds is live
> at once: by the Mute button since 0.6.1, and by M or the space bar with this branch. `unmute()` switches the
> track on whatever the gate did (livekit 0.11.0, `room/track/mod.rs`, `set_muted`), so for up to 2.8 s the
> others can hear the ring through a loudspeaker (not through a headset). Read in the code, not measured. One
> way to close it: in the mute arm of `in_room`, after `t.unmute()`, `if gate_until.is_some() { t.disable();
> gated = true; }`; the gate's end then opens the microphone.
>
> **For e14, in this order:**
> 1. **Build it.** Two things are new to the Windows compiler: C++ in `vendor/webrtc-sys/src/voiceroom_hooks.cpp`
>    (an audio encoder that wraps WebRTC's own, `LossFloorEncoder`; one line in `peer_connection_factory.cpp`)
>    and the `windows-sys` part `Win32_UI_Input_KeyboardAndMouse`. If it does not compile, the error goes back
>    to the cloud session or is fixed there; nothing else in the build changed.
> 2. **The checks as for 0.6.9** (unit tests, `rusttest.js`, the DTX runs, `leakscan.js`, `test/calls.js`
>    and `test/update.js`, with the EXE under Wine where 0.6.9 had them).
> 3. **On his PC, what to look at and what the log says** (`voiceroom-native-log.txt`):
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
>    - Lost packets: one line at each join, `lost packets: …`. `Opus carries a second copy…` only in an
>      encrypted room while the site runs on LiveKit Cloud; on the reserve server it must say `nothing added`
>      as long as that server's entry in `backends.php` says no RED (below).
> 4. **The page's share** is the branch `web-speaker-keys` (from `main`; on GitHub since 2026-11-24 on the
>    owner's word, draft pull request 4 against `main`): the loudspeaker list and the keys M
>    and space bar in `site/index.php` and `site/app.js`, with `bench/keysout.js` (39 checks). Not live.
>    `main` up to c88b7af (Android 2.18.3, the page as live, the move to the new server and its new name) is merged into it
>    without a conflict; with it `bench/calls_test.js` passes its 95 checks.
>    Until it is, the app has a loudspeaker row and keys the live page does not have.
>    The same branch carries the **Android app's keys** (the owner, then: «Also for the android version»): M and
>    the space bar with a keyboard attached (`android/.../MicKeys.kt`, `MainActivity`, `VoiceService`).
>    **Not built**: the cloud session cannot fetch the Android tools. Its 11 unit tests run on a plain JVM
>    and the activity's new block was compiled against Android's own classes; the first real build is
>    e14's, and no version number is set. The other four needed nothing on Android (pull request 4 says why).
>
> **Networks that block the room's ports** (work and school Wi-Fi that lets only 443 out). **Rewritten
> 2026-11-24, late: the site left Metanet that evening.** What follows about the new server is in the
> repository since 23:16 that day (`main`: `deploy/vps/nginx/voice.conf`, `livekit.yaml`, `data/lib.php`) and
> in the e14 sessions' transcripts; it was not looked at on the live site: a rented machine at Infomaniak with
> nginx on 443 (TCP, and UDP for HTTP/3) serving only the page, its files, the PHP and the downloads; the join
> stream and the reserve's signalling on TCP 50443 (`wss-front.mjs`, as before); and the site's own LiveKit as
> the reserve media server with its sound on 50742, UDP first and TCP as the fallback, no relay (TURN off).
> The rooms run on LiveKit Cloud, as before the move.
> - **On LiveKit Cloud (the normal case):** such a network gets into the rooms: the page is on 443 and
>   LiveKit Cloud is reached on 443, with its own relay for the sound. What it cannot reach is port 50443,
>   the join stream. Read in the code: this app then looks at the join list every 30 s, so a join is shown
>   late, and **a call does not ring here at all** (nothing asks for calls while the stream is down;
>   `api::Site::incoming` exists and is not called). A page rings by Web Push where notifications are allowed,
>   Android by Firebase. **Since the move this is small to close, on the server:** nginx on 443 can pass
>   `/events` on to the program behind 50443 (a stream of events is a plain request; buffering off, a long read
>   timeout). The stream's address then changes in four places: `site/index.php` (the default of `VR_STREAM`
>   and the `connect-src` line), `LIVE_EVENTS` in `src/app/main.rs`, `eventsURL` in `windows/main.go`, and the
>   security page's words. Apps already installed keep asking 50443, so that port stays open too. Not tried;
>   the server is e14's.
> - **While the site is switched to the reserve server:** such a network cannot get into rooms at all
>   (signalling on 50443, sound on 50742). Metanet allowed nothing else; the new machine does: the signalling
>   through nginx on 443 (`/rtc`, a WebSocket; then `ws_url` in `data/lib.php`), and for the sound a relay on
>   443. LiveKit's own relay over TLS would have to listen on 443 to help, and nginx holds that port; one
>   address can serve both by server name (nginx's `stream` part reading the name first, a second name for
>   the relay), or the relay is Cloudflare's (1,000 GB a month free, credentials for 48 hours at most, so
>   join.php would hand them out and every app take them). None of it tried, none chosen.
> - **And the reserve can do UDP now**, which Metanet could not. It still gets no RED: `data/lib.php` leaves
>   it off unless a media server's entry switches it on (its comment still calls the reserve's sound TCP), and
>   the entries, which are not in git, do so for LiveKit Cloud only (so said in the e14 session). With RED on
>   for the reserve, its plain rooms get RED and its encrypted rooms this branch's second copy (`RESULT.md`,
>   "0.7.0", lost packets).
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
> - **0.6.6 (2026-11-25, PUBLISHED 00:11 on the owner's «Yes, publish»; EXE sha256 7458907209d1f715…5f2314,
>   41688064 bytes; zip Bridge/from-sygnif/voiceroom-0.6.6-windows-x64.zip; gate (second run, with the window
>   fix): unit 38+38, rusttest 28, leak clean, calls 37 + 10, update bench 24/24, dry publish signed; the live
>   windows-native.json's "sig" verified against `update::KEY`; Bird's security section is live with it;
>   committed and pushed as 318e49e): the app updates itself** (the owner «ok it
>   should», «task rust with 0.6.5», later moved to 0.6.6; ~/vr-native-050/UPDATES.md "Windows: what changes").
>   `src/app/update.rs`: windows-native.json carries "sig", an Ed25519 signature over a fixed text (`payload`:
>   version, exe, size, sha256); the app takes an offer only if the signature holds for the key built in
>   (`update::KEY`; private half in pass `sygnif/voiceroom/WINDOWS_UPDATE_KEY`, made 2026-11-24 on his «Yes, create
>   it», used only by publish.sh), the version is newer and the download has the signed size and SHA-256. Looks at
>   the start (first 10 s round) and every 6 h in the session's outer loop, so never in a room. Notice in the join
>   card ("Voice Room native X is available." + Update, `Hooks::auto_update` for the bench) and the icon's menu
>   ("Update to …", "Check for updates"). The swap: download to VoiceRoomNative.exe.new beside the EXE, rename the
>   running EXE to .old, put the new one in place, start it with `--updated <pid>`, `Tray::end`; the new one
>   waits for the old pid (`update::wait_for`), then removes .old (`remove_leftover`, also at every start). No
>   admin rights; an unwritable folder changes nothing and says so. publish.sh signs (key through a pipe only),
>   verifies the signature and refuses an EXE carrying the bench key or not carrying the pass key. Bench:
>   `test/update.js` with the feature `bench-update-key` (test key, no secret): forged, older/same, raised version,
>   wrong file, never in a room, the notice, the Linux take, one real self-update under Wine. First bench run
>   (as 0.6.5) 24/24; the first 0.6.6 gate (without the window fix) all green incl. update 24/24 and a dry
>   publish signed with the pass key. Users install 0.6.6 by hand once; 0.6.5 and older have no updater.
>   Also in 0.6.6: the window opens inside the work area (the owner, 0.6.5: «why is the app apearing cut off»; via
>   Bird): it opened 880 points tall centred on the whole screen and was only shrunk, so on 1920x1080 at 150 %
>   (720 points) its top stayed above the screen. Now `ui::work_area` (Windows' SPI_GETWORKAREA in points, else
>   the monitor) fits the height (94 % - 40, at most 880) and moves the window into it (OuterPosition, top never
>   above the work area). Checked on a 1280x720 virtual screen: Linux 470x637 at y 22, the EXE under Wine its
>   content at y 52 (title bar room above), bottom 689.
> - **0.6.7 (2026-11-25, PUBLISHED 08:44 CET (0.6.8 since 10:24), committed and pushed with 0.6.8; EXE sha256 260c05c80c273676…c29945, 41665024 bytes; gate
>   (scratchpad gate067.sh, 01:16-01:26): unit 38+38, rusttest 28, leak clean, calls 45 (37 + 8 for Remove) + 18
>   with this EXE under Wine (10 + 8), update bench 24/24, dry publish signed): the owner's Remove asks in a dialog.**
>   The owner: «remove button for owner account doesnt work for users. owner has to be able to kick out users».
>   Found: on the VPS no removal ever arrived (nginx: his 0.6.6 sent six owner.php POSTs at 00:40:24-48, all
>   mute/unmute, all 200; joins.log has no "OWNER removed" since 2026-11-18). On the bench the same path works
>   every way it was tried (Linux and the EXE under Wine; an owner room and the main room; joined or by answering
>   a call; the user talking and unmuting): Remove, then the question's Remove, and the site removes them
>   (status 200) and their client gets LiveKit's reason 4. So the step that failed on his laptop is the second
>   one: 0.6.6 and older asked in a small line under the list ("Remove X from the room?" + two pills, the
>   first also labelled Remove), which he did not answer. Now `App::kick_dialog`: egui's Modal, a card over the
>   dimmed window that takes every click until answered (Escape or a click beside it cancels), as the page asks
>   in the browser's dialog and Android in an AlertDialog. The birds fly under the dimming while it is open
>   (`Birds::draw(.., under)`). Bench part 9 in test/calls.js clicks for real (xdotool on the window, where the
>   app says its buttons are: `VOICEROOM_BOXES_EVERY=1`, marks `kick:pill:<identity>`, `kick:confirm`,
>   `kick:cancel`): the dialog, Escape keeps him in, Remove puts him out (site status 200, reason 4), his row goes;
>   also in the Wine run of the published EXE. Not changed: a removed person can join again at once (2026-11-18:
>   Simsn was back 7 s after "OWNER removed"); the site's reply says "To keep them out, revoke them under People".
> - **0.6.8 (2026-11-25, PUBLISHED 10:24 on the owner's «publish 0.6.8» (DTX off decided ~09:50 via the seat); the
>   live windows-native.json's "sig" verified against `update::KEY`, the live EXE is the gate build; zip
>   Bridge/from-sygnif/voiceroom-0.6.8-windows-x64.zip; committed and pushed on the owner's «commit and push 0.6.7 and
>   0.6.8», right after 0.6.7's own commit; EXE sha256
>   2633efe9f638648c…c94659, 41679872 bytes; gate (scratchpad gate068.sh, 09:25-09:41): unit 40+40, rusttest 28,
>   DTX 4 cases, leak clean, calls 45 + 18, update bench 24/24, dry publish signed): DTX as join.php says.**
>   Asked by the owner seat (audio plan ~/voice-room/AUDIO-PLAN-2026-11-25.md step 1; report
>   ~/voice-room/AUDIO-REPORT-rust.md). `Join::dtx` = join.php's "dtx" when it is a JSON true/false, else on (a site
>   without the field: as up to 0.6.7); `engine::publish_options(dtx, red, e2ee, bitrate)`; the app logs
>   `joined "<room>", DTX on|off`. The SDK sends it as AddTrackRequest.disableDtx; the media server then writes
>   `usedtx=1` into its answer or not. Bird's join.php (09:11, uncommitted): `'dtx' => !empty($cfg['dtx'])`, so off
>   unless backends.php says true. The console tool's JSON now has "dtx", sent.header_bytes and sent.codec (the
>   Opus line the answer settled on); `test/quiet.sh` sends 60 s of digital silence (`--mic tone:0`). Bench, 60 s,
>   RED on: DTX on 295 packets (4.9/s), 1.25 kbit/s payload, 2.04 kbit/s with RTP headers; DTX off 2998 packets
>   (50/s), 45.96 kbit/s, 53.96 kbit/s; 0.6.7 unchanged by the field. Found on the bench's LiveKit 1.13.6: in 6 of
>   21 runs it missed the track while writing the answer and copied the offer's Opus line (`stereo=1`, no usedtx),
>   so DTX was off whatever the app asked (0.6.7 too); its log then lacks "found track by SDP cid". The gate
>   repeats such runs (scratchpad dtx/srv.py reads the server's log). Not checked on LiveKit Cloud or the VPS.
>   Found right after this publish (the owner's 0.6.6: "The download was not the signed file, so nothing was
>   changed."): `update_run` takes the offer from the last check, so a version published since then (here 0.6.8
>   over an offered 0.6.7) is larger or differs, and every Update fails until the next check (the icon menu's
>   "Check for updates", a restart, or the 6-hour look). The app refuses rightly; nothing breaks. Fix for the next
>   version: fetch the version file again right before downloading and take that offer.
> - **0.6.9 (2026-11-25, PUBLISHED 11:17 on the owner's «publish» (after «Yes, fix in 0.6.9» and «also make it so i
>   can update now via app on rust»); the live windows-native.json's "sig" verified against `update::KEY`, the live
>   EXE is the gate build; zip Bridge/from-sygnif/voiceroom-0.6.9-windows-x64.zip; committed and pushed on the
>   owner's «commit and push 0.6.9»; EXE sha256
>   b7ef43b6061bb196…68bd2, 41694208 bytes; gate (scratchpad gate069.sh, after 511 s waiting for the load,
>   10:54-11:16): unit 41+41, rusttest 28, DTX 4 cases (the bench server's race met in 4 of 6 runs), leak clean,
>   calls 45 + 18, update bench 31/31, dry publish signed): Update looks again right before downloading.**
>   `session::update_run` first calls `fresh_offer` (update::check: a changed offer replaces the shown one; nothing
>   newer any more says "… is the latest version." and downloads nothing; a failed look keeps the old offer), then
>   downloads. A file that is still not the offered one (`update::NotTheOffer`, a typed error instead of matching
>   words) makes it look once more and try a changed offer once. test/update.js 4b (published after the look: the new
>   offer is taken, no "not the signed file") and 4c (published during the download: it looks once more and takes
>   it); part 3 now raises to NEWER, not a fixed "0.6.9". The owner's 0.6.6 meanwhile reached 0.6.8 at 10:42 through
>   the menu's "Check for updates" (nginx). Apps from 0.6.6 to 0.6.8 keep the old way, so their offer can go stale at
>   a publish; the README tells them to use "Check for updates" then.
> - **0.6.5 (2026-11-24, PUBLISHED 23:41 on the owner's «publish 0.6.5 when green», committed and pushed on his
>   «commit and push 0.6.5»; EXE sha256 a77db2b83764f72e…aaf72, 41520640 bytes; zip
>   Bridge/from-sygnif/voiceroom-0.6.5-windows-x64.zip; gate: unit 34+34, rusttest 28, leak clean, calls 37 + 10
>   with this EXE under Wine; the EXE carries the new note and not the old one): the own media server is called
>   Infomaniak.** The owner: «switch to infomaniak. we can not accept mislabling» (via the owner seat; the site
>   renamed it at 23:25, main 9f8c740: backend id and usage key "infomaniak"). The dashboard's block reads
>   usage.infomaniak (usage.metanet only from an older site), heading "Infomaniak", note "Infomaniak VPS Lite in
>   Switzerland (1 vCPU, 2 GB), paid by the year. Audio over UDP, TCP as fallback." (the page's words).
>   Current-state paths to ~/voice-room (the repo folder since 23:20; ~/voice-metanet is a link to it); history
>   lines keep naming Metanet where it was Metanet. The updater, written as 0.6.5, moved to 0.6.6 (git stash
>   "native updater (written as 0.6.5, to become 0.6.6)").
> - **0.6.4 (2026-11-24, PUBLISHED 23:07 on the owner's «Yes, publish»; EXE sha256 8b376e66764a57b9…5ab329,
>   41520128 bytes; zip Bridge/from-sygnif/voiceroom-0.6.4-windows-x64.zip; gate: unit 34+34, rusttest 28, leak
>   clean, calls 37 + 10 with this EXE under Wine. The first 0.6.4 build of 22:47, ea1d72cb…, had the badge
>   after the name and never left e14).** (1) The request number as a red badge like Telegram's (the owner ~22:30
>   via the owner seat, his phone's launcher badges as the example), then moved (his «i want it like this on the
>   left outer corner», in Bird's session): `widgets::BADGE_RED` #E53935, the number white in `theme::sans_bold`,
>   no halo, a circle for 1 to 9, a pill for "9+", on the pill's top-left outer corner (the page's ::after at
>   top/left -.7em, 1.6em round, font .78em; Android's acctBadge); the pill shows the name alone, and a click on
>   the badge is a click on the pill.
>   (2) The owner's new ring (~22:28, the Chopin line on his join pop; the owner seat copied it in, replacing a
>   3.2 s version from ~22:25): `assets/ring.wav` 2.8 s (md5 4e449d2b, the same file as main's sounds/ring.wav
>   and the live page), `sound::RING_LENGTH` 2800 ms for the in-room microphone gate, and the unit test
>   `the_ring_length_is_the_ring_files_length` that reads the WAV's real length.
> - **0.6.3 (2026-11-24, PUBLISHED 22:13 on the owner's «publish 0.6.3 when green»; EXE sha256
>   a14ff66cd0a61d51…f35c3, 41481216 bytes; zip Bridge/from-sygnif/voiceroom-0.6.3-windows-x64.zip; gate: unit
>   33+33, rusttest 28 (one first run failed check 5 at block 11 while the pp34 emulator took ~700 % CPU; the rerun
>   at load < 6 passed), leak clean, calls 37 + 10 with this EXE under Wine).** The number of open contact
>   requests on the account pill (owner, via the owner seat: «also make a info number showing on account name if
>   there is a contact request»): `widgets::badge_text` (nothing at 0, "9+" above 9) drawn by
>   `widgets::account_pill` as a seal bubble with the page's soft ring after the name, the same look Bird uses on
>   the page and in Android 2.18.3. A contact event from the join stream marks the book stale and `topbar` asks
>   for it at once (`book_asked`), not with the session's next 10 s round; `load_book` logs "contacts: N
>   request(s) waiting" when the count changes. Not in a room (the pill isn't shown there). Bench: test/calls.js
>   part 8 (Cara's open request = 1, Dan asks: 2 within 202 ms, picture badge.png).
> - **0.6.2 (2026-11-24, PUBLISHED 21:08 on the Infomaniak VPS on the owner's «Yes, publish» (he had told the owner
>   seat «ja publizieren»); EXE sha256 2647705daa5a9282…b40e2, 41483264 bytes; zip
>   Bridge/from-sygnif/voiceroom-0.6.2-windows-x64.zip; gate: unit 32+32, rusttest 28, leak clean, calls 33 + 10
>   with this EXE under Wine).** The caller's line for a callee shows only
>   while it rings and once joined ("Joined" for a minute: `session::keep_placed`, `JOINED_SHOWN`); declined, no
>   answer, hung up, here, not a contact: gone at once; no "Done" button (owner, via Bird: «The account called is
>   only visible while calling and if joined, not after call didnt come trhough»). Same rule as page/Android 2.18.1.
> - **0.6.1 (2026-11-24, PUBLISHED ~17:05 on the owner's «Yes do Windows app» and «Make sure all version see
>   this»; EXE sha256 0edc93f7bb196fbb…a27e4, 41500160 bytes; zip Bridge/from-sygnif/voiceroom-0.6.1-windows-x64.zip;
>   gate: unit 31+31, rusttest 28, leak clean, calls 30 + 10 with this EXE under Wine).** He first called the
>   in-room chime «not a ring», then, told it is the receiver in a room, «Ok no then is ok leave it»: it stays. in a room a call rings once every 7 s ("call
>   waiting": `session::RING_EVERY`, `Sfx::ring`, half level following the volume, the microphone gated for the
>   ring's 2.4 s + 0.4 s; gates never cut short), as the page and Android do; 0.6.0 played one plop. "Calls ring on
>   this computer" moved to where the account is changed (owner: «Locate it where indi accounts have their
>   settings of profile management», «I said the switch should be only on the page where account is modified»):
>   "Name and password" for a login, the top of the owner dashboard (`App::calls_switch`). test/calls.js 30.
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
> under Wine. Build and publish from e14 only (`publish.sh`), each publish on his word. Since 2026-11-24 ~20:30
> the site runs on the Infomaniak VPS (200.234.71.24): `publish.sh` uploads over `ssh voicehost` (the user
> voiceroom, home /srv/voice), no longer to Metanet.

A Voice Room client without any browser engine: LiveKit's Rust SDK with WebRTC compiled in, a window drawn
with egui, one Windows EXE cross-built on e14. It looks like the web app (voice.entrosana.com) and is meant
to replace the WebView2 Windows app later. Full history and test results: `RESULT.md`. Changes to LiveKit's
glue code: `VENDOR.md`. The site's side (the owner dashboard's data; the app's link on the room page):
`server/README.md`.

## If you are a cloud session (not on e14)

You have this branch: the code, the tests, the bench scripts, the docs, and the owner's findings quoted below.
You do **not** have what lives on e14, the owner's Linux machine: its toolchain (`~/rust-toolchain`), its docker
bench and the recorded speech `reactivity.js` used, Wine with the sound driver off, Nextcloud (where the owner's
packages and his PC's log are), the live server (since 2026-11-24 the Infomaniak VPS, `ssh voicehost`; before
that Metanet) and the password vault.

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

1. **Updates from inside the apps** (the Rust app has them since 0.6.6, e14's own, see its entry above;
   Android as below): his raw plan, refined, is `UPDATES.md` at the repository's top. In short: no new file on the site. Android since 2.16 lets the browser install the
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
   does give way to the system's own on the cloud session's branch (stand-in number 0.7.0).
8. The app's log (`voiceroom-native-log.txt`) is added to at every start and has no upper limit: small, but
   worth a limit before many people have the app (with the updater's version).
9. Users of today's Windows app do not see the new link inside that app: it replaces the page's "Get the
   app" line with its own (`windows/main.go`). If they are to hear of the native app there, that app needs a
   new version; his to say.
