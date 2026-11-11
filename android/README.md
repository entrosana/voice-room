# Voice Room for Android (v2, native)

Own app, not a browser wrapper: Kotlin + LiveKit Android SDK 2.28.1. The
website is only asked for a join token (`join.php`, same contract as the web
page) and told about the join (`notify.php` "joined", so subscribers get their
push). Package `com.entrosana.voiceroom`, signed with `keystore/voiceroom.jks`
like v1 (the Trusted Web Activity), so v2 installs as an update; minSdk 26.

- `VoiceService`: foreground service (type microphone) that holds the room;
  keeps going with the screen off, Mute / Leave in its notification. Call
  audio with WebRTC's software echo canceller and noise suppression (vendor
  hardware AEC off, as in sygnif-call); headset first, else loudspeaker;
  "Your microphone" under Mute / Leave names the device in use in full
  (2.5: a headset's own mic, else the phone's; Android routes mic and sound
  together) and lists what the phone offers to pick from.
- Quality Saver / Standard / High = 24 / 48 / 96 kbit/s, changed live on the
  sender (`Sender.java`), stepping down to 16 / 24 / 48 while LiveKit rates
  your link poor, back up after 15 s good (as app.js).
- `Meter`: each person's ring is fed only by their own audio track (WebRTC
  sink, 256-point FFT, Blackman, 0.7 smoothing, -100..-30 dB, app.js's bar
  mapping). `LogoView` is the talking header ring. Speaking = cyan frame.
- Personal logins as on the web since 2026-11-09 (join.php `setup` / `user` /
  `login` / `account` / `logout`): a personal link opened on the phone
  (`https://voice.entrosana.com/#k=...`, App Link on path `/` only) or pasted
  into the login works once, to choose your own password; then Log in = name +
  password, which gives a device login with no expiry. Remember me = kept in
  the app, otherwise until the app is closed. The corner menu has "Name and
  password" and "Log out" (which tells the server).
- join.php's request and answer shapes are now a contract with installed apps:
  a web change there needs an app update too (bump versionCode, same key).

- "Tell me when someone joins" (own card under the join or room card, so it works outside the room too; turning it on needs a join within 30 days): Firebase Cloud Messaging.
  Firebase project `voice-room-7e214` (account swifty2get@gmail.com, free
  Spark plan); the app's config is `res/values/firebase.xml` (no
  google-services plugin). The phone's FCM token is registered through
  notify.php `{"action":"subscribe","grant","fcm"}` and stored in subs.json
  next to the browsers; the server sends through `voice-data/fcm.php` with the
  key of service account `voice-room-push` (role Firebase Cloud Messaging
  API Admin only; vault `sygnif/metanet/VOICE_FCM_SA`, Metanet
  `~/voice-data/fcm-sa.json`). `php ~/voice-data/admin.php notify list` shows
  app subscriptions as "Android app (FCM)".
- Reaching a closed app (2.6): with notifications on, the app asks Android once
  "Let Voice Room always run in the background?" (battery optimisation off; also
  keeps the call alive with the screen off) and keeps an "Allow in the background"
  button in the card until it is allowed. On brands with their own Autostart switch
  (Xiaomi, Huawei/Honor, Oppo/Realme/OnePlus, Vivo, Asus) an "Open Autostart
  settings" button opens it; that switch can't be read, so the button stays.
- In-app update: the app reads `https://voice.entrosana.com/download/version.json`
  (on start, at most every 30 min, or via "Voice Room x.y · Check for updates" at the bottom), downloads
  the APK, checks its SHA-256 and hands it to PackageInstaller (Android asks to
  confirm; it only accepts the same signing key). 2.1 and older have no updater:
  install 2.2+ once by hand.
- Not in the app: the owner's Mute/Remove buttons (the owner dashboard does that).

Build: `./build.sh` (release) · `./build.sh --debug-x86` (emulator).
Publish: `./publish.sh` uploads the APK, then version.json (apps update themselves).
Bump `versionCode` for every release; `-Pvcode=N` overrides it for updater tests.
Firebase CLI: `~/.local/share/firebase-cli/node_modules/.bin/firebase` (logged out;
`firebase login --no-localhost` again when the project needs changes).
Test: `test/smoke.sh` on e14's emulator, against a throwaway LiveKit dev
server in docker, never the live room. `src/debug/` (DebugJoinActivity,
cleartext) exists only in debug builds.
