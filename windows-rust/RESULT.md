# Native Windows client in Rust: prototype result

2026-11-18, e14. Asked for by the owner: «what can we do to be fully chrome independent? no external
browser. all independent self sustaining», then «what about a rust version».

## In short

- **Built:** `voiceroom`, a console client in Rust on LiveKit's Rust SDK (`livekit` 0.11.0), about 950 lines.
  WebRTC is compiled into the program. There is no browser engine in it: no WebView2, no Edge or Chrome.
- **The Windows EXE is built on e14 (Linux), without root:** one file of 31.3 MB that needs only DLLs
  Windows itself has. No C runtime to install, nothing beside the EXE.
- **On the bench it works**, as a Linux program and as the Windows EXE under Wine: it gets a token from
  `join.php`, joins, talks and hears with browser peers, also in an end-to-end encrypted room.
- **Not proven:** anything on a real Windows PC, and the microphone and loudspeaker path anywhere.
  Every sound test used a test tone in place of a microphone. See "Not tested".

## Since the first report: the app with its own window (2026-11-23)

The owner clicked the 0.1.0 EXE and nothing seemed to start: a console program without a command prints a
usage line and closes at once. Two answers, in this order.

**0.1.1, the console tool.** Started without a command (a double click) it runs a guided test: sound devices,
key check, then questions for a room; nothing joins unless a room number is typed. The window stays open until
Enter, and everything shown goes to `voiceroom-log.txt` beside the EXE (never a password). The sound devices
are now checked before the site is asked for a join, so a missing microphone cannot leave an unused join behind.

**0.2.0, the app.** The owner: «i would like to be able to open it as the current app as an own app», «give it
a mark that differents its from current voice room, rest should be identical», then «change the native to
native rust build. more subtle writing. rm the current color behind native».

- The package now builds two programs: `voiceroom` (the app, `src/app/`, `VoiceRoomNative.exe`, no console
  window) and `voiceroom-cli` (the console tool above, `src/main.rs`). Both take the join, the key and the
  encryption settings from one shared module, `src/engine.rs`.
- The window is drawn by egui (eframe 0.31.1, OpenGL). No browser engine, no system web view.
- It rebuilds the current page from the page's own files: colours, sizes and paddings from `site/style.css`
  (both of its looks; it follows the system's light or dark setting as the page does), the icons from
  `site/index.php`, Inconsolata from the page's woff2, and Calibri where the system has it (Windows) with its
  metric twin Carlito as the fallback. `assets/prepare.py` regenerates all of that from the site.
- The mark: the words "native rust build" in small quiet letters beside the title and in the title bar, and an
  amber dot on the app icon. Nothing else is meant to differ.
- In it: the general login (room list with badges and head counts, name, room password), "Copy link to this
  room", the room view (status, the encryption note, people with the speaking frame and voice bars, "muted"),
  Options (microphone, mic quality, noise suppression Off or Standard), Mute, Leave, the page's own messages
  (wrong password, name taken, whose audio can't be decrypted), settings remembered in
  `%LOCALAPPDATA%\VoiceRoomNative`, and a log beside the EXE.
- **Not in it yet:** individual login and owner sign-in, the private room's settings, join notifications and the
  tray icon, updates from inside the app, Strong noise suppression and the volume slider (both need the
  `webrtc-sys` patch below), the plop when someone joins, the notification card, a single-instance check.
  A change of mic quality counts from the next join on.

Tested on the bench, pictures in `shots/`:
- The window was drawn on a virtual display, by the Linux build and by the Windows EXE under Wine; both look the
  same. Measured against screenshots of the page, the ground and the translucent parts have the page's colours.
- The Windows EXE under Wine joined the encrypted room with its test tone: a listener with the key heard the tone
  (4,213 clean windows in 10.7 s), a listener without the key received 0 clean windows. With a wrong password
  the join card says "Wrong password." and the site logged the refusal.
- The EXE is a GUI program (no console window) with icon and version details; it imports only DLLs of Windows
  (`OPENGL32`, `GDI32`, `USER32`, `uiautomationcore` and the like).

- The console tool, whose join code now goes through the shared module, passed its full bench test again with
  the 0.2.0 builds: 28 of 28 with the Linux build and 28 of 28 with the Windows EXE under Wine.
- The microphone list in Options was drawn with made-up device names (`VOICEROOM_FAKE_MICS`), since the bench has
  no microphone for the app: `shots/5-…` and `shots/6-…`.

On Nextcloud for the owner since 2026-11-23: `Bridge/from-sygnif/voiceroom-0.2.0-windows-x64.zip` (15.4 MB:
`VoiceRoomNative.exe` and `README.txt`), SHA-256 `b7514fc74bf296508bcfd4766e0648ab47eca1f4e2b262864dea9a694dcd58e4`;
the EXE inside: `429acc417e4e8e848b8887171680d243d7e61526193a763a21a927466a7e8dfd`. That EXE was built just before
the made-up-microphones test aid was added; the source differs from it by that aid only.

Not tested: a real Windows PC (does the window open there, is Calibri picked up, display scaling, OpenGL on that
PC's graphics driver), and as before the microphone and loudspeaker path.

One thing learnt: egui 0.31 premultiplies translucent colours in linear light, which makes every glow, badge
wash and ring far stronger than a browser shows them. `theme::alpha` premultiplies in plain sRGB instead; with
that the measured colours match the page.

## 0.3.0 (2026-11-23): what the owner missed after his first test on Windows

He ran 0.2.0 on a real Windows PC. The window opens there («rest looking good so far»). What he reported:
«the animation of voice is not working», «individual login is missing. with backend to edit account or own
room. for owner account owner backend», «also the tell me when someone joins functions i see missing», «also
make sure you transport the joining and leaving sound we have», and the question «how much influence do you
have on the framing» (answered in the conversation; nothing was changed on the frame).

**What 0.3.0 adds**

- **Rings from real sound.** The others' rings: the app taps what arrives from each person (after decryption
  and decoding) and does what the page's `AnalyserNode` does: the newest 256 samples, Blackman window, 40 bins,
  smoothing 0.7, -100 to -30 dB, then the page's 20 mirrored bars with fast attack and slow decay
  (`ui.rs` `Meter::hear`). Your own ring: the sound engine captures the microphone itself and hands the app no
  samples, only how loud it is (`get_stats`, the media source's total energy, 12 times a second). So your own
  ring follows that loudness, in a voice's usual shape (`Meter::own`). The header ring is now drawn by the app
  from the page's own formulas (`widgets::logo`): outside the room the drawn logo, in the room its bars follow
  the loudest voice per band, the core swells, the outer ring turns.
- **Individual login.** The pill in the top right corner ("Individual login" / "General login", or your name
  with its menu). Login card with "Remember me on this device"; "Joining as <name>"; "Name and password";
  "Your private room": make it with a password (the salt is made here, only the proof goes to the site) or
  open, its name, list or hide, copy link, delete. What a browser asks in a dialog (open room, delete, remove
  someone) stands in the card as a question with two small buttons. A personal link is pasted into the login's
  name field and leads to "Choose your password".
- **Owner.** Signs in at the same card with name and password; the site's cookie is kept if "Remember me" is
  ticked. In a room the owner has Mute, Unmute and Remove on everyone but themself (`owner.php`); an individual
  login has the same in their own private room (`join.php` "moderate"). "Owner dashboard" in the menu opens the
  dashboard in the browser: it is a page of forms, the site has no data interface for it.
- **"Tell me when someone joins".** The switch in its own card under the join card and the room. As the
  current Windows app: with the proof of the last join the app listens to the site's join stream and, while
  that is down, looks at the join list every 30 s (`watch.rs`); a join becomes a Windows notification
  "<name> Joined" with the plop, not for your own login, not twice within a minute, without the plop while you
  are in a room. Closing the window keeps the app in the notification area (after leaving the room); the icon's
  menu has Open, the switch, Start with Windows, Show a test notification, Quit; its tooltip says who is in the
  room (`tray.rs`, Windows only). One app at a time: a second start brings the first one's window up.
- **"I am in".** After joining, the page tells the site so (`notify.php` "joined"), and only then the others are
  told. 0.2.0 never said it: a join with it was announced to nobody. 0.3.0 does; the console tool only with
  `--announce`.
- **The join and leave sounds.** The owner's two files, by the page's rules (`session.rs` `Sfx`): a plop when
  someone joins the room you are in, the same backwards when someone leaves; at once when someone's audio stops
  arriving (2.5 s without a packet) or the media server reports them lost, and then not again when the server
  drops them; none for the people already there, none within 0.7 s of the last one. They play through Windows'
  own player at 0.6 of their level; for 0.52 s the microphone sends silence, so the plop cannot reach the others
  through it (`sound.rs`). The Linux build only logs them.
- The login, the owner's cookie, the proof of the last join and the notification switch are kept in
  `account.json` beside `settings.json` (never a password). Every log line now carries the time, and the log
  says when the microphone delivers sound, or warns after 8 s without any.

**Tested on the bench (2026-11-23), never the live rooms**

- *By real clicks.* `test/drive.sh` runs the app's real window on a virtual display and clicks and types in it
  (xdotool). Done that way with the Linux build: individual login (Anna), a wrong then the right current
  password in "Name and password" (the name change shows in the pill and in the room's name), a private room
  made with a password and listed, joined (end-to-end encrypted), a guest in it muted and removed (the guest's
  own program reported the mute and the disconnect, and had heard the app's tone at 100 %), the room deleted,
  log out; the kept login survives a restart and is gone after logging out; owner sign-in, join, a guest muted
  and removed through `owner.php`; a new person's personal link pasted into the login, two passwords that
  differ ("The two passwords don't match."), then "Password saved. You are logged in.".
  Unmuting could not be finished there: the bench's media server answers "remote unmute not enabled". The app
  showed that answer, as the page would.
- *The private-room card against the page.* `test/pagecmp.js` takes the page's card on the bench;
  `shots/15-…` shows the two side by side.
- *Rings.* A second participant sending a 1000 Hz tone: its ring shows bars only near the top (the band of
  1 kHz), the app's own ring bars all round, the header ring moves (`shots/11-…`).
- *Sounds.* A guest joined and left, a second guest's program was killed: plop at the join, plop at the leave,
  plop at the second join, and 3.7 s after the kill the leave plop, once (the server's own drop later brought no
  second one). A listener recorded the app's microphone meanwhile: exactly four silent stretches of 0.50 s, at
  those four moments.
- *Notifications.* With the app outside the room, a guest who says "I am in" (`--announce`) reached the app
  through the join list ("join number 1: shown", notification with the plop). Against a stand-in for the join
  stream (`test/sse.py`, since the bench has none) two joins arrived the moment they were written, one of them
  split over two writes.
- *The Windows EXE under Wine* (no sound driver): the window; the icon in Wine's notification area with its
  menu (`shots/17-…`); closing the window (Alt+F4) keeps the program running and hides the window, with the
  first-time note handed to the system; a second start ends within 0.1 s and brings the first window back;
  "Show a test notification", the switch (it flips in the window and in `account.json`), "Start with Windows"
  (the Run entry appears with `--tray` and goes again), a start with `--tray` (window not shown), "Open", "Quit"
  (in a room: the room is left first). In the encrypted bench room a listener with the key received 5,344 clean
  windows of the app's tone in 14.0 s, a listener without it 0 (`shots/16-…`).
- The console tool's full test again: 28 of 28 with the Linux build of 0.3.0. (Not rerun with the Windows EXE
  of the console tool this time; its join code did not change.)
- Unit tests: 4 pass (key vectors, the join proof's person, the notification's text).

**One thing found on the way:** on the Windows build the sound engine logs one warning twelve times a second
once someone has left a room (it comes with each reading of the microphone's loudness). The app's log now
leaves the engine's warnings out and keeps its errors; `RUST_LOG=libwebrtc=warn` brings them back.

**Not tested:** anything of this on a real Windows PC: the icon and its menu in the real notification area,
Windows' own notifications (Do Not Disturb, the app's notifications switched off), the plop through real
loudspeakers and whether the 0.5 s of microphone silence covers it, "Start with Windows" after a real
restart. The live site's join stream (only the stand-in). As before: microphone, loudspeaker, echo.

**Not in 0.3.0:** the owner dashboard inside the app (the site would have to hand out its data, a change on
the server); Strong noise suppression and the volume slider (the `webrtc-sys` patch); updates from inside the
app; your own ring as a real spectrum (the engine gives the app no samples of its own microphone).

On Nextcloud since 2026-11-23: `Bridge/from-sygnif/voiceroom-0.3.0-windows-x64.zip` (15.9 MB:
`VoiceRoomNative.exe` and `README.txt`), SHA-256 `27488fa256bef94ae4161b95f9b2875a07fb564a6d20f36b70a30e61b667e2f3`
(downloaded back and compared); the EXE inside: `c2bb42354560ef241fb0e55ffeca1be4d07b7cf73e63fe4c7490193033d7ae20`.

## 0.4.0 (2026-11-23): the web app's sound and look, and the owner dashboard

After 0.3.0 the owner wrote: «the owner dashboard should be included in the app.», «volume and noise filter
should be equal to web app. also the reactivness of the voice triggered movement of pattern should be more
complex and reactive. look at web app for reference», and, with a picture of the web app's ring, «the voice
pattern should render equally to web app».

**The sound engine got three small additions** (`vendor/webrtc-sys`, a copy of LiveKit's glue code with five
changes, all listed in `VENDOR.md`): a hook into the microphone's sound after WebRTC's own processing, a look
at what is about to be played, and a volume for everything that is played. LiveKit's Rust crates are untouched.
With them:

- **Noise suppression Off, Standard, Strong, as in the web app.** Strong is RNNoise (`nnnoiseless` 0.5.2, the
  same network the web app runs as WebAssembly) on WebRTC's own 10 ms pieces; WebRTC's own filter is off then,
  as in the web app (`src/app/audio.rs`).
- **The volume slider**, 0 to 100 %: 50 % is the sound as it arrives, 100 % twice that, 0 % silent. The room's
  plops follow it (0.6 of their level at 50 % and above, as in the page).
- **Your own ring from your microphone's real sound**, as it is sent (after the filter). 0.3.0 only knew how
  loud it was.

**The voice pattern, drawn as the web app draws it.**
- A bug that was there since 0.2.0: the engine reports who is speaking as changes only, and the app took each
  report for the whole list. So only one row lit up at a time, and your own often never. Each person's own
  speaking state is used now.
- The glow: the web app's canvas draws the bars with a shadow of their own colour, blurred by 2 + avg * 10 of
  the canvas's pixels. The app now follows that blur (a bell shape across each bar, thinner for short bars,
  tighter on high-resolution screens): `widgets::ring`.
- The row: the page's box to the pixel (1 px border, 2 px padding, 64 px canvas: 70 px high) and its lit frame.
- Checked with fixed bars: `test/calib.html` draws five patterns with the web app's own canvas code,
  `VOICEROOM_RING_TEST=1` the same five natively, `test/calcmp.py` lays them on each other. Mean cyan at
  26.5 / 28 / 30 / 32 / 34 pt from the centre, web | native, at double size: a voice's slope 0.57|0.56 0.39|0.38
  0.23|0.24 0.11|0.12 0.00|0.00; all bars half 0.61|0.59 0.59|0.57 0.45|0.47 0.06|0.05 0.00|0.00; near silent
  0.27|0.25 0.01|0.01; all full 0.59|0.59 0.59|0.57 0.56|0.53 0.49|0.49 0.11|0.14; one peak 0.37|0.37 0.12|0.12
  0.06|0.06 0.02|0.02. Before: up to 0.2 apart. `shots/18-…` (web on top, native below), `shots/19-…` (both
  in the bench room with the same sound).
- **Whistle birds**, as in the web app since the same day (`src/app/ui/birds.rs` from `site/birds.js`): the
  same test for a whistle (1024 samples, one pure tone between 650 and 4500 Hz with 90 % of the energy, six
  looks in a row), the page's three shapes, the page's flight path. `shots/20-…`.

**The owner dashboard in the app** (`src/app/ui/dash.rs`): every card of the page at /owner, in the page's
words: in the rooms now (mute, unmute, remove), rooms (close, open, delete, password also end-to-end encrypted,
remove password, rename, list or unlist, link, new room, main room password), private rooms (delete), usage
this month, media server, individual logins (new link, revoke, new personal link, the guests of the last 30
days), your owner account, sign out, sign out on all devices. It reads the site again every 10 s while open.
- It needs the site to hand the dashboard out as data: `server/owner-app-data.py` adds that to
  `site/switch.php` (a header a foreign web page cannot send; the owner cookie as for the page; the page
  itself untouched). **Live since 2026-11-23, 11:28, on the owner's «Deploy it»** (how, and what was checked:
  `server/README.md`); `site/switch.php` in the working tree is that file, not committed. Against a site
  without it the card says so and offers the browser.
- An end-to-end encrypted room's password is turned into its proof on this device, as the page's script does.

**Tested (bench and Wine, never the live rooms)**
- Unit tests, 10, Linux build and Windows build (the Windows test program under Wine): noise through WebRTC's
  own processing with the hook in place: Strong off +0.0 dB, Strong on -25.4 dB; RNNoise alone: settled noise
  between stretches of a voice-like sound 36.0 dB quieter, the stretches with the voice -0.8 dB; the whistle
  test; the notification texts; the key vectors.
- Volume, measured inside the engine on what would be played (`VOICEROOM_PLAYOUT_LOG=1`), a guest sending a
  tone at -13.5 dBFS: 50 % -13.5 dBFS, 25 % -19.5, 100 % -7.5, 0 % silence.
- Dashboard by real clicks (`test/drive.sh`, tall window): close and delete a room, the fold-out, an end-to-end
  encrypted password (then joined with it; a wrong one refused), mute and remove a guest, revoke a person, a new
  personal link (shown once), a wrong current password (message at the form), sign out on all devices (the old
  sign-in then gets 401); the list of people in the rooms followed a guest's join by itself.
  `shots/21-…` (web left, native right).
- The whistle birds in the bench room, web page and native app side by side with a whistling participant:
  `shots/20-…`.
- The console tool's full test, which shares the engine: 28 of 28 with the Linux build of 0.4.0.
- The Windows EXE under Wine: in the encrypted bench room with Strong chosen and the volume at 100 %, a
  listener with the key received 5,163 clean windows of the app's tone in 14.0 s, one without it 0; what would
  be played measured -7.5 dBFS in every full second (the guest's tone arrives at -13.5); birds flew
  (`shots/23-…`); the dashboard was drawn; quit from the icon's menu ended the program.
- A site without the change: the card that says so, with "Open in the browser".

**Not tested:** all of this on a real Windows PC, and with a real microphone anywhere: how Strong sounds with a
voice and real noise, whether the filter costs noticeable processor time there, the volume through real
loudspeakers, the ring from a real microphone. The dashboard against the live site (it has no data interface
yet). Not clicked through in the dashboard, though they send the same forms: rename, list and unlist, remove a
password, the main room password, deleting a private room, a new link for an existing person, the media server
switch, a successful account change, reopening the password sign-in.

**Not in 0.4.0:** updates from inside the app.

On Nextcloud since 2026-11-23: `Bridge/from-sygnif/voiceroom-0.4.0-windows-x64.zip` (16.4 MB), SHA-256
`cf2e4e7ebce3e34393ad3d71b0bdb0a0931ccc67c798cdca7e5e68b194c7a22d` (downloaded back and compared; replaced once
the same day, after the site change went live, with corrected notes in `README.txt` and the same EXE); the EXE
inside: `0fcf75cc93fd85867eade6abc4ad2be194f2102592c06072661ba370ccab9084`.

## 0.5.0 (2026-11-23): as the web app, measured

After the owner's test of 0.4.0 on his Windows laptop («its not reactive enough. compare with web app … also
the birds dont work») and then, with the first fixes in front of him: «i see from here that the ring still isnt
1:1 like the web app». Written and tested in a cloud session (Linux, the bench, no Windows): what "the same
as the web app" means is now a checklist with a measurement behind every line, `PARITY.md`. In short:

**Sound**
- The microphone on Windows: WebRTC took the sound device's own echo canceller, which on Windows records at
  16 kHz mono. The app's hook got no 48 kHz sound: no ring from your own voice, no birds for your own whistle,
  Strong not applied, and the others heard 8 kHz of bandwidth. The device's own effects are no longer offered to
  WebRTC (`VENDOR.md`); it keeps its software canceller, as a browser does.
- A microphone that does run at 8, 16 or 32 kHz (a headset in hands-free mode) is taken as it is: a rate
  changer around RNNoise and into the ring.
- Mic quality counts at once and steps down while the media server rates the connection weak (24 / 48 / 96 to
  16 / 24 / 48 kbit/s, back 15 s after it is good again), as the page's `adapt()`.

**Rings and birds**
- The rings run on a clock of their own, 60 looks a second (the owner's choice; the page has 30), no longer
  whenever a frame happened to be drawn (9 to 20 a second on the bench). The sound is read at the moment it is
  played, to the sample, as a browser's analyser does.
- With the same speech in the same room: each bar's average within 0.014 of the page's (a bar is 0 to 1),
  movement per second 1.03 against 1.02, the two in step (0.90).
- The ring's picture against the page's canvas with the same bars: 0.7 to 2.9 of 255 apart (0.4.0: 2.7 to 5.8).
- The whistle rule and the flock with the numbers the page and the Android app got (3 looks, 92 %, -62 dB;
  3 birds at once, 150 ms apart, 22 at most).

**Look**
- Every part within 1 px of the page's, dark and light, in eight states (0.4.0: 43 parts off, up to 13 px);
  tops and heights now within 0.1 px.
- Painted as the page: the ground with the page's own grain (0.7 of 255 from a browser's), CSS shadows as a
  browser paints them, letters at the size asked for, set to the quarter pixel, with as much ink as Chromium's,
  each line on the browser's baseline. The page's picture and the window's laid on each other: 2 to 4.5 of 255
  apart (0.4.0: 6 to 9).
- Windows' Calibri gets the heights a browser reads from it. Checked with a font that has Calibri's numbers in
  Calibri's place: not one pixel differs from the app's own font.

**What the page does and the app did not**
- No microphone, or no sound device at all, no longer stops the join: you are in the room and hear the others,
  they see you as muted, and "Enable microphone" (or Unmute) looks for one again without rejoining.
- The microphone list follows a headset plugged in or out. A microphone that does not open: the one before is
  opened again, and the page's two sentences say which you are left with.
- "Link to <room> copied." in the card's message line; someone without a microphone shown as muted; the line
  between the open Options' head and body.

**Tested** (bench, Linux build; never the live rooms): 23 unit tests (the sound ones run through WebRTC's own
processing); `test/rusttest.js` 28 of 28; `test/layout.sh` and `test/paintcmp.py`, dark and light;
`test/ground.sh`; `test/calibri.sh`; `test/speakrow.sh` (the lit row of someone speaking, within 2 of 255 of
the page's); the ring comparison and the ring drawing; `test/micrun.sh`: the real
microphone path on a sound server of the test's own (no hardware): joined without any sound device, enabled after
one appeared, the list following, a switch, an unplugged microphone picked, with a web visitor as witness for
what the others see.

**Not tested:** anything on Windows. The EXE of 0.5.0 is not built (the cloud session may not fetch Microsoft's
SDK without the owner's word; e14 builds it): so no Wine checks, no package. On a real PC: the microphone at its
own rate (the log must say "echo cancellation Software" and "at 48 kHz"), the ring and the birds from a real
voice, the look beside the page in his browser (Windows draws letters its own way there), a microphone that is
there but will not open, the plops and notifications again.

**Not in 0.5.0:** updates from inside the app (next, the owner's plan of 2026-11-23). And one thing a browser
does by itself: when the sound device in use is unplugged in the middle of a call, the app does not move to
another one; pick one in Options (the list is current) or rejoin.

## 0.5.1 (2026-11-23): your own voice as a browser hears it

0.5.0 went on the room page the same evening (on the owner's «pub now», as "Windows native 0.5.0" beside the
other two apps), and he tried it on his PC: «seems to work but whistle = birds doesnt work», «sound ring is
still not same as web. doesnt react», «generally the reactive should be higher. the web still reacts way
stronger on the sound. its should react the same».

The bench had not shown it, and could not: every comparison of rings so far was between two listeners to the
same talker, and those match (they still do: 0.010). What had never been laid beside the page was the app's
*own* ring, from its own microphone. That is what he looks at when he tries the app alone. Three things were
found; the first is the one that fits his words.

**1. The gain control was not a browser's.** A browser gives the web app WebRTC's second gain control: it
follows the voice and adds up to 50 dB, so a quiet microphone ends as loud as a strong one. The app got the
first one, in a mode that wants to turn the system's microphone slider; outside a browser nothing turns it, and
what is left is a fixed 7 dB or so (`VENDOR.md`). A laptop's microphone is a quiet one. Measured with the same
recording as the microphone of a browser with the page and of the app (`test/ownring.sh`; how high the own
ring stood on average, a bar is 0 to 1):

| The microphone | The page | The app, 0.5.0 | The app, 0.5.1 |
|---|---|---|---|
| as recorded | 0.39 | 0.48 | 0.40 |
| 15 dB quieter | 0.39 | 0.31 | 0.40 |
| 30 dB quieter | 0.39 | 0.13 | 0.39 |

The ring is drawn from what is sent, so the others heard the same difference: the app was louder than the web
app with a strong microphone and much quieter with a weak one. Now it is the browser's gain control, with
WebRTC's own numbers. What a browser also does and the app cannot: turn the system's microphone slider up.

**2. The noise filter's switch did nothing on a computer.** "Off" and "Standard" were the same: WebRTC's own
filter stayed on in both, because LiveKit's switch for it only reaches a phone's built-in filter. With
"Strong" both filters ran, where the page switches the browser's off and lets RNNoise work alone. `PARITY.md`
had line 4 ticked on the strength of Strong and the volume; Off against Standard had not been measured. Now
the filter is switched in WebRTC's audio processing itself. With a fan behind the voice, the app's own ring
follows the page's within 0.005, with Off and with Standard. A whistle gets through Strong more often now (8 of
11 on the bench, before 5), as on the page: one filter, not two.

**3. The rings and the whistle test leaned on the sound arriving evenly**, a 10 ms piece every 10 ms, as it
does on the bench. Whether his PC hands it over that way is not known, so nothing leans on it any more:
- The whistle test took a look that found no new sound for the end of a whistle. With the microphone's sound
  arriving eight pieces at a time, the bench heard no whistle at all (0 of 8; now 8 of 8). Such a look is no
  look now: it neither counts for a whistle nor ends one.
- The rings saw only the last piece of such a bunch and then stood still until the next. Now the sound is
  played through at its own speed, as a browser's sound engine does, and the rings follow that
  (`audio::Tail`). Sound that comes evenly is seen as before.
- A ring's rise and fall were counted per look, on the trust that the clock keeps 60 looks a second. Now they
  go by the time that has passed: a computer that keeps another pace shows the same ring.

**The log says why.** A stay in a room now ends with lines that would have answered his three sentences:
what the microphone's processing is set to; in how many looks his own ring got the microphone's sound and how
high it stood; what the whistle test saw (how many looks, how many with a whistle's tone, the look that came
closest, with its share of the sound and its level); and how evenly his microphone's sound and the others'
arrived.

**Tested** (bench, Linux build): 27 unit tests (4 new: an uneven clock, a look without new sound, even and
bunched arrival); `test/ownring.sh` at three microphone levels, and with a fan behind the voice with Off and
Standard; `test/whistlerun.sh` (a whistle through the real microphone path: 11 of 11 with Off and Standard, 8
with Strong; with bunched arrival all); `test/micrun.sh` (6 steps); the ring comparison for a talker (bars
within 0.010); `test/rusttest.js` 28 of 28.

**Not tested, and not known:** anything on Windows, again. His log of 0.5.0 never reached the session that
wrote this (the EXE came from the page, so its log lies beside it on his PC), so which of the three it was on
his PC is a reading of his words, not a finding: 1 fits them. The Windows EXE of 0.5.1 is e14's to build.

## 0.7.0 (2026-11-24): loudspeaker, keys, updates, lost packets, blocked networks

(Written and measured as 0.5.6, on top of 0.5.5. Since then e14 published 0.6.0 to 0.6.5 (contacts and
calls, the ring in a room, the number of open contact requests, a new ring), all merged in. The number 0.7.0 is a
stand-in: this branch called itself 0.6.1 and then 0.6.2, and e14 published a version of its own under each
within hours; whoever publishes this gives it its number. The measurements below are 0.5.6's; after each
merge the bench tests were run again, and so was the calls' own test, `test/calls.js`: 37 of 37 with the
Linux build on top of 0.6.5. `HANDOFF.md`, top.)

The owner, asked what the apps still lack: «Do loudspeaker choice, loss protection, network restrictions,
updates for native, keyboard shortcuts push to talk. Only this nothing else». Written in a cloud session;
everything below is proven on the bench only. Nothing of it has run on Windows, and the parts that exist
only on Windows (the icon's menu entries, the keys for every window, the updater's swap of a running EXE)
are type-checked against the Windows bindings (`test/wincheck.sh`) and no more. The page's share of the
loudspeaker choice and the keys is on the branch `web-speaker-keys` (from `main`; draft pull request 4), not
live.

**Loudspeaker choice.** "Your loudspeaker" in Options, under the microphone, when there are two or more to
choose from: "Default" (the system's own, and it follows the system) and each device by name. The choice is
kept (`settings.json`, "out") and taken again at the next join if the device is there; one that is unplugged
during a call gives way to the system's own within three seconds. `test/outrun.sh`, with two loudspeakers that
go nowhere on the test's own sound server, reads from the sound server where the app's sound really goes: the
system's own after joining, the picked one at once after the click, the system's own after unplugging, the
picked one from the start after a restart. One thing found on the way: a choice made before the join did
not survive the sound engine's start, so it is applied again right after connecting. Not covered: the two
plops (and 0.6.0's ring for a call) are played by Windows itself (`PlaySound`), so they stay on the system's
own loudspeaker.

**The microphone's keys.** In the window, as on the page: M mutes and unmutes; while you are muted, the space
bar talks for as long as it is held. Not while a field is typed in, not with Ctrl or Alt held, and where Tab
has taken the keyboard to a button, the space bar presses that button. The Mute button says so when the
pointer rests on it, in the page's words. `test/keysrun.sh` presses real keys (17 steps; a web visitor in the
room is the witness): a short tap ends muted, M during a hold mutes and the release then changes nothing, the
window losing the keyboard ends a hold. Who holds the microphone open is the room thread's to know
(`mic_keys.rs`), so two quick presses of the button now end where they should, too.
Besides the page, on Windows only and off until chosen ("Microphone keys in every window" in the icon's
menu): one key to mute and unmute (Ctrl+Shift+M or F7) and one to hold for talking (F8, F9 or Pause), for when
a game or a document has the keyboard. Windows hands a registered key to this app alone, so they are
registered only while you are in a room, and a key another program holds is said in a notification. Single
keys only for the hold: of a combination one key comes up first, and the other would start typing into the
window in front. **This part has never run.**

**Updates from inside the app.** The plan of `../UPDATES.md`, built: the app looks at
`download/windows-native.json` four seconds after its start and every six hours, never in a room. A newer
version shows a line above the join card with "Update"; the click fetches the EXE beside the running one,
checks its size and SHA-256 against the version file, puts it in the program's place, starts it and ends;
the new one waits for the old to end and clears its file away. **The version file must be signed** (Ed25519
over version, file name, size and hash) with a key whose public half is compiled into the app
(`update-key.pub`): the site alone cannot make the app run something. There is no key yet, so a build takes
no update and says so in its log; making the key is the owner's and e14's step (`HANDOFF.md`).
`test/updaterun.sh`, with a key of the test's own: found by itself, nothing fetched before the click;
fetched, swapped, restarted, the old file gone; a file that is not the signed one refused and the program
untouched; a version file signed with another key ignored; a signed offer of an older version ignored.
`publish.sh` signs, and refuses an EXE that does not carry the key it signs with.

**Lost packets in encrypted rooms.** In a room that is not encrypted, RED carries a copy of each packet in
the next. In an encrypted room it cannot (the media server would have to read it), and Opus's own second copy
stays off: the encoder adds it only when the media server reports loss on the way up to it, and of loss on
the way down to a listener it never hears. Now the app tells its encoder to expect 10 % loss wherever
join.php allows RED but the room is encrypted (`engine.rs` `loss_floor`; the change in LiveKit's glue code:
`VENDOR.md`). Measured with `test/lossrun.js` (this machine's firewall drops packets on their way from the
media server to a browser that listens; 30 s of speech each; "made up" is the share of the sound the
listener had to invent):

| Lost on the way | Encrypted room, before | Encrypted room, 0.7.0 | For comparison: plain room with RED |
|---|---|---|---|
| 5 % | 4.5 % made up | 0.5 % | |
| 10 % | 9.9 % | 2.2 % | 0.9 % |
| 20 % | 19.1 % | 6.8 % | |

The bitrate stays the same (56 kbit/s with headers; RED: 91). What it costs: the second copy takes its bits
from the first, and by the encoder's own rule (read in its source, not measured here) it gives up the top of
the spectrum to fit the copy in at 24 kbit/s (12 instead of 20 kHz), and more at 16 kbit/s. How it sounds was
not judged by ear. Told to expect 5 % or 20 %, the result was the same within the spread of
single runs. **Where this matters and where not** (rewritten 2026-11-24, late: the site left Metanet that
evening for a rented server at Infomaniak; `livekit.yaml` and `deploy/vps/` on `main` since then, not looked
at on the live site): the app adds the copy only where join.php says RED may be used, and that is LiveKit
Cloud, where the rooms normally run. The reserve media server is the new machine's own LiveKit now. Unlike
Metanet's, which could only do TCP (nothing lost there, only late), it is reached over UDP, but join.php
still says "no RED" for it (`data/lib.php`: off unless a media server's entry switches it on), so there the
app changes nothing. With UDP there, switching RED on for the reserve would
give its plain rooms RED and its encrypted rooms this second copy: e14's to decide, not tried. **And it covers only what this app sends.** A browser talking in the same
encrypted room: 8.2 % made up at 10 % loss, and a page cannot change that (what the encoder expects is not a
page's to set; LiveKit's "loss proxying" switch on the bench's media server changed nothing: in 1.13.6's source no
code switches it on). The Android app
could do what this app does; it was not touched.

**Networks that block the room's ports.** What changed in the app: it now says so after one try, about
15 s, as the page does. LiveKit's Rust layer tries four times, so the message used to come after a minute
(`test/blockedrun.sh`: the bench's firewall drops what goes to the media server's sound ports; 16 s with the
app's start). Who is shut out (the rooms normally run on LiveKit Cloud; the reserve is the site's own media
server, since 2026-11-24 on the rented machine at Infomaniak): on LiveKit Cloud a network that lets only 443
out gets into the rooms and misses only the join stream on port 50443. Without it this app shows joins up to
30 s late and **does not ring for a call** (read in the code: nothing asks for calls while the stream is
down); a page still rings by Web Push where notifications are allowed, Android by Firebase. Switched to the
reserve server, such a network cannot get in at all (signalling on 50443, sound on 50742). Since the move
both can be closed on the server itself, which Metanet did not allow. `HANDOFF.md` has both cases and the
ways round them, none tried.

Tests: `cargo test --bin voiceroom` 38 (0.5.5: 29; with e14's own tests after the merges 40 on 0.6.0, 42 on 0.6.3 and 43 on 0.6.4 and 0.6.5); the bench scripts named above; `test/layout.sh` with
the loudspeaker row; `rusttest.js` 28 of 28 again with the encoder change.

## How it is built

`./build.sh` (both), `./build.sh linux`, `./build.sh windows` (writes `dist/VoiceRoomNative.exe` and `dist/voiceroom-cli.exe`). All tools sit in `~/rust-toolchain`
(4.4 GB with Wine, which is only for tests), nothing is installed system-wide.

| Piece | Version | Where from |
|---|---|---|
| Rust | 1.100.0, targets `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-msvc` | rustup, installer checked against its published SHA-256 |
| LLVM (clang, clang-cl, lld-link, llvm-lib) | 21.1.8 | apt.llvm.org packages for Ubuntu 24.04, each checked against the index's SHA-256, unpacked not installed |
| cargo-xwin | 0.23.1 | crates.io, built from source |
| Microsoft C runtime and Windows SDK | CRT 14.44.35220, SDK 10.0.26100 (1.1 GB) | Microsoft's servers, via cargo-xwin |
| WebRTC, prebuilt | tag `webrtc-a545de4` (`webrtc.lib` 89 MB) | LiveKit's GitHub releases, fetched by `webrtc-sys` 0.3.54 |

- LiveKit's `webrtc-sys` needs **clang 21 or later** on Linux, because it compiles against Chromium's own
  libc++. Ubuntu 24.04 offers clang 20 at most, hence apt.llvm.org.
- Microsoft's files are under the **Visual Studio Build Tools licence**
  (https://visualstudio.microsoft.com/license-terms/mlt031519/). It says the files are "to use solely with
  Visual Studio Community, Visual Studio Professional, and Visual Studio Enterprise". The owner accepted it
  for this on 2026-11-18.
- `.cargo/config.toml` sets `crt-static` for the Windows target, as LiveKit's own builds do: Microsoft's
  C runtime is linked into the EXE.
- Build times on e14 (8 cores, `-j 6`): first Linux build 3 min 09 s, first Windows build 2 min 34 s after
  the downloads, a rebuild after a source change about 12 s plus linking.

The EXE imports only: `advapi32, api-ms-win-core-synch-l1-2-0, bcrypt, bcryptprimitives, crypt32, iphlpapi,
kernel32, msdmo, ntdll, ole32, user32, winmm, ws2_32`. It is a 64-bit console program and needs Windows 10
or later (Rust's Windows target does).

## What the program does

```
voiceroom selftest                      key derivation against the server's two test vectors
voiceroom devices                       microphones and loudspeakers as WebRTC sees them
voiceroom rooms --site URL              the room list
voiceroom join  --site URL --name NAME [--password PW] [--room ID|NAME|LINKPART]
                [--mic platform|tone|tone:HZ|none] [--mic-device N|ID|NAME] [--speaker-device N|ID|NAME]
                [--aec on|off] [--ns on|off] [--agc on|off] [--bitrate BPS] [--seconds N] [--json]
```

- Joining goes through `join.php` exactly as the Android app does it (`src/api.rs`): room list with
  `want`, `unlock` for an encrypted room, then the join with `password` or `auth`.
- An encrypted room's key is derived on the device (`src/keys.rs`, same as `PrivateKey` in `Rooms.kt`);
  the password is never sent. LiveKit's frame encryption gets the same settings as the page and the Android
  app: one shared key, no ratcheting (`ratchet_window_size` 0), `failure_tolerance` -1, salt
  `LKFrameEncryptionKey`, PBKDF2, key ring 16. RED is left off in encrypted rooms, DTX is on, 48 kbit/s.
- `--mic platform` uses `PlatformAudio`: WebRTC's own audio device module opens the microphone and plays the
  others, with echo cancellation, noise suppression and gain control (all software on desktop).
- `--mic tone` sends a test tone (880 Hz) and touches no sound device. This is what the bench tests use.
- While joined: `m` + Enter mutes or unmutes, `q` + Enter leaves.
- TLS is rustls with Mozilla's root certificates, compiled in. The first build used the system's TLS
  (schannel on Windows); under Wine its certificate revocation check cannot run, so HTTPS could not be tested.
  With rustls the same code runs everywhere. The price: the root list ages with the EXE and is renewed only
  by an update of the app.

## Tested on the bench (never the live rooms)

Bench: the rooms bench (LiveKit dev server in docker, the real PHP code on localhost:8790). Browser peers are
Chromium with fake microphones that send pure tones (440 Hz). "Hears" means: after decryption and decoding,
the right tone dominates the sound.

`test/rusttest.js`, 28 checks. State of the runs, honestly:
- First build (system TLS): 28 of 28 with the Linux build, 28 of 28 with the Windows EXE under Wine.
- Final build (rustls, the one in `dist/`): 28 of 28 with the Linux build; 27 of 28 with the Windows EXE under
  Wine. The one failure was the listener-without-key check, which then still used the coarse per-block count:
  one 20 ms block at 880 Hz (block 19). That run was not recorded, so it cannot be examined afterwards; the
  recorded runs below show what such single blocks are. The check now uses the sample-level scan instead
  (`--record` plus `sinescan.py`). A last scan of 12 recorded runs with the final build finished: 0 clean windows
  of the talker's tone without the key in every run (6 with the Linux build talking, 6 with the Windows EXE
  under Wine), about 2,380 per run with the key.
- Rerun on 2026-11-23 with the changed test and the final build: **28 of 28 with the Linux build, 28 of 28 with
  the Windows EXE under Wine.** In the Linux run the coarse count fired three times, at 440 Hz, in the keyless
  recording of a talker who sent 880 Hz, while the scan of the same recording found no clean window at 880,
  440 or 1320 Hz: the chance effect described below, this time on record.


| What | Result |
|---|---|
| Key derivation matches the server's vectors | yes; 310,000 rounds take 34 to 44 ms on e14 |
| Main room and a room with its own password: right password in, wrong one refused | yes |
| Open room: the page lists the client, hears its 880 Hz, the client hears the browser's 440 Hz, the page drops it when it leaves | yes |
| Encrypted room, wrong password | refused before any connection |
| Encrypted room: browser hears the client decrypted, client hears the browser decrypted, no decryption message, state `Ok` on both sides | yes |
| Control, right proof but wrong key: neither side understands the other, the page names whose audio can't be decrypted | yes |
| Listener without the key, in the room before the client starts talking | sound arrives, never a clean stretch of the tone (see below) |

**Nothing audible without the key, from the first frame** (the Android app sent up to about 0.4 s
unencrypted until 2.14, so this was checked closely). `test/leakscan.js` records what a listener without the
key receives and scans it sample by sample (`test/sinescan.py`: 10 ms windows in 2.5 ms steps; a window
counts when a sine at the talker's frequency explains over 90 % of it at the talker's level). The talker's
tone was varied (880 or 1320 Hz), since a leak would follow the talker's frequency.

| Talker | Runs | Clean windows of the talker's tone without the key | With the key |
|---|---|---|---|
| Linux build | 12 | 0 | about 2,360 per run |
| Windows EXE under Wine | 12 | 0 | about 2,400 per run |

A coarser test (20 ms blocks, the tone holds over 35 % of the block's energy) does fire now and then on the
keyless recordings: 20 times in 6,857 blocks, at all five frequencies it looks for, including three nobody
sent. In those blocks a sine explains 35 to 49 % of the energy at arbitrary levels. Undecryptable sound
decodes to noise that sometimes resembles a tone for one block; it is not the talker's tone (`test/coarse.py`).
The talker's own frequencies were not hit more often than frequencies nobody sent. Limit of the method: an
unencrypted start (several frames in a row) would certainly show as clean tone; a single stray frame in the
middle might decode badly and is judged by that frequency comparison. The table is from the first build.

Also seen:
- A listener without the key hears loud noise (about -12 dBFS), not silence. With a wrong key the engine
  drops the frames and gives silence.
- Unencrypted room: 196 kB in 16 s (48 kbit/s plus RED). Encrypted: 67 kB in 9 s.
- HTTPS to the live site (the room list only, no join) works from both builds.
- Without any sound device the engine still joins and sends silence. The prototype now stops with
  "no microphone found" instead.

## Not tested

- **Real Windows.** Nothing here ran on Windows. Wine 9.0 (Ubuntu's packages, unpacked in
  `~/rust-toolchain/wine`) shows that the EXE starts, talks HTTP and HTTPS, joins, encrypts and decrypts. It
  says nothing about Windows' sound system, about real schannel or real network stacks, or about anti-virus
  reactions to an unsigned EXE.
- **Microphone and loudspeaker** (`--mic platform`, `devices`, `--mic-device`, `--speaker-device`): written,
  never run with a device. e14's sound server carries the SYGNIF call audio ("SYGNIF call -> GPT ear",
  "GPT mouth -> SYGNIF call"); a test there could have played tones into a call, so I kept away from it. Under
  Wine sound was switched off for the same reason. So echo cancellation, noise suppression, gain control and
  device choice are untested, and they are what a real Windows PC is needed for.
- **The secure media connection** (`wss://` to LiveKit Cloud). The bench uses `ws://`.
- Reconnects, long sessions, CPU and memory use, muting from the console, the owner's remote mute.

## The brief's "done" list

1. An EXE built for Windows gets a token from a bench copy of `join.php` and joins: **yes** (under Wine).
2. It publishes the microphone through `PlatformAudio` and plays the others: **written, not run** (see above).
   With a test tone in place of the microphone: yes.
3. Encrypted room in both directions with a web client: **yes**.
4. Microphone and loudspeaker can be chosen: **written, not run**.
5. This file.

## Answers to the open questions

**Can Go take the engine's callbacks?** No longer a question: Rust uses the SDK directly.

**Strong noise suppression (RNNoise) in `PlatformAudio` mode.** Read from the source, not tried. There is no
hook in `livekit` 0.11.0, `libwebrtc` 0.4.1 or `webrtc-sys` 0.3.54. WebRTC itself has one, and it is in the
library LiveKit ships: `BuiltinAudioProcessingBuilder::SetCapturePostProcessing` with `CustomProcessing`
(`api/audio/builtin_audio_processing_builder.h`, `api/audio/audio_processing.h`). `webrtc-sys` creates that
builder in `src/peer_connection_factory.cpp` without using it. Three ways:
1. Patch `webrtc-sys` to pass a capture post-processor that calls RNNoise (`[patch.crates-io]`, a few dozen
   lines of C++ and bridge code; WebRTC itself is not rebuilt). This is how LiveKit's Android SDK offers it.
   Recommended; worth offering to LiveKit upstream.
2. Own capture and playback: WASAPI by hand, the SDK's `AudioProcessingModule` (`process_stream`,
   `process_reverse_stream`, `set_stream_delay_ms`), RNNoise, then `NativeAudioSource`. Full control, but
   aligning the echo canceller becomes our job, which is the risk `PlatformAudio` avoids.
3. Ship with Standard only (WebRTC's own noise suppression, on by default) and add Strong later.

**Volume above normal per listener.** Not exposed: no volume or gain on remote tracks in the Rust layer.
WebRTC has `AudioSourceInterface::SetVolume` (`api/media_stream_interface.h`) and `AudioReceiveStream::SetGain`
in the shipped library, so the same patch route applies. Up to 100 % Windows' own per-app volume would do
without a patch (not tried).

**Silencing the microphone during the join/leave plop.** `LocalAudioTrack::disable()` and `enable()` exist:
silence without signalling a mute, the same as the page's `track.enabled = false`. Not exercised in a test.
The plop itself can be played with Windows' `PlaySound` (`winmm` is linked already).

**Which toolkit for the real window.** Recommendation from knowledge, nothing built: **egui (eframe with wgpu)**.
- No browser engine; it draws itself. Not Tauri, which is Rust around the same WebView2.
- LiveKit's own Rust example app uses egui with wgpu, so the combination with this SDK's runtime is known.
- MIT/Apache licence, no conditions beyond the notices.
- Screen readers through AccessKit.
- It repaints only on events if written that way, so it can idle at near zero CPU; in the tray there is no
  window at all.
- Alternative: Slint (retained mode, a software renderer for PCs without usable graphics drivers, AccessKit).
  Its free licence for desktop apps asks for a visible attribution; check the current terms before choosing.
- Native Win32 controls would be the smallest and most native, but Windows-only, which gives up Mac and Linux.

**What replaces the Go app's shell** (`windows/main.go`, `logic.go`). Nothing built:
- Tray icon and menu: the `tray-icon` and `muda` crates.
- Join notifications: the tray balloon through `Shell_NotifyIconW`, as the Go app does it; the feed polling
  (`join.php` `feed` and `peek`) with `reqwest`.
- One instance only: a named mutex, and bringing the running window forward.
- Start with Windows: the `Run` key in the registry.
- Self-update: port `logic.go` (download, SHA-256 check, swap the EXE, restart); `sha2` is already in use.

## Licences of what the EXE contains

- 186 Rust packages: MIT, Apache-2.0, BSD, ISC, Zlib or Unicode licences. The one outside that family is
  `webpki-roots` (Mozilla's root list, CDLA-Permissive-2.0).
- LiveKit's SDK: Apache-2.0.
- WebRTC and what it bundles: BSD-style; LiveKit's package carries `LICENSE.md` (197 kB, 26 parts). A released
  app has to ship these notices, as the Android app does for RNNoise.
- Microsoft's C runtime, linked in statically, under the Build Tools licence named above.
- Since 0.4.0: RNNoise in Rust (`nnnoiseless` 0.5.2 with its network, BSD-3-Clause) and its Fourier transform
  packages (MIT or Apache-2.0). `vendor/webrtc-sys` stays under LiveKit's Apache-2.0; the changed files say so.
- Since 0.5.0: `vendor/epaint` (egui's painter, MIT or Apache-2.0, changed as `VENDOR.md` lists). The ground's
  grain (`assets/grain-1x.png`, `-2x.png`) is the page's own noise rule as a browser paints it, no third
  party's picture.

## Files

- `Cargo.toml`, `Cargo.lock`, `.cargo/config.toml`, `build.sh`, `build.rs` (icon and version details of the Windows EXE)
- `src/app/` (the app: `main.rs`, `ui.rs` the window and its cards, `widgets.rs`, `theme.rs`, `session.rs` the room
  and the account, `watch.rs` join notifications, `tray.rs` the icon in the notification area, `sound.rs` the two
  plops, `settings.rs`), `src/engine.rs` (shared), `assets/` (icons, fonts, the two sounds, `prepare.py`),
  `res/voiceroom-native.ico`, `shots/` (pictures of the window)
- `test/drive.sh` (clicks and types in the real window on a virtual display, also for the Windows EXE under
  Wine), `test/sse.py` (a stand-in for the site's join stream), `test/pagecmp.js` (the page's card for comparison)
- `vendor/webrtc-sys` with `VENDOR.md` (LiveKit's glue code plus the sound hooks), `src/app/audio.rs` (Strong,
  volume, the own microphone's sound), `src/app/ui/dash.rs` (the owner dashboard), `src/app/ui/birds.rs`,
  `server/` (the site's side of the dashboard: `owner-app-data.py`, `README.md`; not applied to `site/`)
- `test/calib.html`, `test/calib.js`, `test/nativecal.sh`, `test/calcmp.py`, `test/measure.py`,
  `test/pagering.js` (the ring, web app against native)
- Since 0.5.0: `PARITY.md` (what "as the web app" means, line by line), `src/app/levels.rs` (the rings' clock),
  `src/app/ground.rs`, `src/app/shadow.rs`, `vendor/epaint`, `tools/setup-toolchain.sh`, `test/bench/` (the
  bench's own scripts, with or without docker), and the checks: `test/reactrun.sh` + `test/ringcmp.py` (ring
  movement), `test/layout.sh` + `layout.js` + `layoutcmp.py` (where the parts are), `test/paintcmp.py` (how they
  are painted), `test/ground.sh` + `ground.js` + `groundcmp.py`, `test/speakrow.sh` + `speakrow.js` + `speakcmp.py`,
  `test/calibri.sh`, `test/micrun.sh` +
  `sound.sh` + `peer.js` (the real microphone path)
- `src/main.rs` (commands, join, encryption, microphone), `src/api.rs` (`join.php`), `src/keys.rs` (key
  derivation, with the server's vectors as tests), `src/meter.rs` (loudness and test tones)
- `test/rusttest.js`, `test/leakscan.js`, `test/sinescan.py`, `test/coarse.py`, `test/prep.sh`,
  `test/voiceroom-wine`. They need the rooms bench folder in `RB` (it lives in a session scratchpad:
  `setup.sh`, `sync.sh`, `fixture.py`, `spectrum.js`, tone files).
- `dist/voiceroom.exe` and its SHA-256 (not in git, like `target/`), and `dist/voiceroom-0.1.0-windows-x64.zip`
  (the EXE plus `README.txt` with the test steps). The zip was put on Nextcloud for the owner on 2026-11-23:
  `Bridge/from-sygnif/voiceroom-0.1.0-windows-x64.zip`, SHA-256
  `19d8400fc64fd05d77f916b2e461f2b71bac181561f13e7c71791295208d501f`; the EXE inside:
  `6a396e5e60055ec42375cdef29715303439b8899059ff3934c89d7cb8e315d9f`.

Nothing is committed. Test aids in the program: `--test-wrong-key`, `--test-no-e2ee`, `--record DIR`.

## Suggested next steps

1. e14 builds the Windows EXE of 0.5.0, runs the unit tests' Windows build and the checks under Wine, packages
   it and puts it on Nextcloud (`HANDOFF.md`).
2. The owner tests 0.5.0 on his Windows PC, the page beside it: the rings, his own ring and the birds from his
   voice, Strong, the look. His log answers the open "PC" points of `PARITY.md`.
3. Updates from inside the app (his plan of 2026-11-23, refined in `UPDATES.md` at the repository's top), then
   replace the WebView2 app.
4. Still open from before: his answer on the window's frame; `site/switch.php` waits for a commit; the page's
   rings at 60 looks a second too, if he wants the two at the same pace again.
