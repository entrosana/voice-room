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
  API Admin only; vault `sygnif/voice-room/VOICE_FCM_SA`, on the VPS
  `~/voice-data/fcm-sa.json`). `php ~/voice-data/admin.php notify list` shows
  app subscriptions as "Android app (FCM)".
- Reaching a closed app (2.6): with notifications on, the app asks Android once
  "Let Voice Room always run in the background?" (battery optimisation off; also
  keeps the call alive with the screen off) and keeps an "Allow in the background"
  button in the card until it is allowed. On brands with their own Autostart switch
  (Xiaomi, Huawei/Honor, Oppo/Realme/OnePlus, Vivo, Asus) an "Open Autostart
  settings" button opens it; that switch can't be read, so the button stays.
- Rooms (2.7, Gianson 2026-11-11: «can you enable different chat rooms? ... every user, also can
  have one private voice room with a own password i can not access unless i have the pw»). The
  join card has a "Room" chooser (hidden while there is only the main room) with join.php
  `{"rooms": true}`'s list for this caller. 2.8: the web page's drop-down (`RoomPicker.kt`; Gianson:
  «make it a dropdown but a good one», «scrollable if its more than 4 rooms», «in exe and app also»):
  a field with the chosen room's name, who is in it (green dot when someone is) and its badges; a
  panel anchored under it with a check mark on the chosen room, at most 4 rooms in view (fewer when
  the screen is too short; the page scrolls up first so the panel never covers the field), the rest
  scrolling with a thin scrollbar and a fade at the bottom; badges drawn as outlined mono spans
  (`BadgeSpan`) in the web colours. The choice is kept on the phone (main room when it is gone). The password field shows only where the chosen room asks for
  one (join.php `pw`; an owner room without a password is open to everyone, "Open room: no password
  needed."); a join sends `room`. Names are unique for guests (409 `name_login` / `name_used`).
  The owner opens, closes and sets passwords for rooms on the dashboard, not in the app.
- Private rooms (2.7): one per individual login, account menu "Your private room": create (password
  twice), link with Share / Copy, change the password (disconnects everyone in it), delete. The
  password never leaves the phone: `Rooms.kt` `PrivateKey` derives
  master = PBKDF2-HMAC-SHA256(password, "voice-room-private|" + salt, iter, 32 bytes) with
  `javax.crypto.Mac` over UTF-8 bytes, auth = base64url(HMAC(master, "auth")) for join.php and
  key = base64url(HMAC(master, "e2ee")), LiveKit's shared frame key (kept in memory, handed to
  `VoiceService` without an Intent). Joining asks `{"unlock": id}` for salt and rounds (the app
  refuses fewer than 100000), shows "Unlocking…" while PBKDF2 runs (1.4 to 2.7 s for 310000 rounds
  on e14's emulator), then joins with `auth`. E2EE as the web page (livekit-client 2.22.2
  `ExternalE2EEKeyProvider` + `setKey`): `BaseKeyProvider` shared key, ratchetWindowSize 0 (2.28.1's
  default is 16), failureTolerance -1, salt "LKFrameEncryptionKey", magic "LK-ROCKS", PBKDF2, frames
  dropped while not ready. In the room: the room's name (not for the main room) and "End-to-end
  encrypted"; the notification says "2 people in Games". `app/src/test/.../PrivateKeyTest.kt`
  (JVM: `gradle testDebugUnitTest`) checks the server side's vectors.
- Open private rooms (2.8, Gianson: «individual rooms should also be able to be without pw»): a
  private room may have no password. join.php's `e2ee` (true only for a private room with a
  password) decides: unlock, PBKDF2 and E2EE only then; an open one is a plain join ("private,
  open", "Open room: no password needed. Not end-to-end encrypted.", no "End-to-end encrypted" line
  in the room). "Your private room" says which it is ("Right now your room is open: ..." / "... has a
  password and is end-to-end encrypted."); an empty password makes it open after a confirmation
  (`{"private": "set", "open": true}`), "Nothing changed." when it already is; any change disconnects
  everyone in it. Encrypted rooms are published without RED, as the web page and livekit-client do.
- Also in 2.8 (Gianson 2026-11-12): a private room's owner can name it («label the chat with a
  custom name, which is resembled in the link»: "Your private room" → "Save name", join.php
  `{"private": "name"}`; the link becomes `#movie-night-<id>`, the old one keeps working), and in
  their own private room (rooms entry `mine`) mute, unmute and remove the others («a individual
  account can mute and remove members from his chat»): Mute / Remove on the others' rows, Unmute only
  for whom they muted (`{"mutes": id}`, asked again ~0.7 s after mutes, as the web page), Remove after
  "Remove <name> from the room?", join.php's message under the room (`{"moderate": ...}`). Never on
  your own row, never for the site owner in a private room. One namespace for names: a guest may get
  409 `name_room` ("That name belongs to a room. ..."), `name_used` covers every room.
- And (2.8, 2026-11-12): every room of join.php's list may carry its `link` ("Copy link to this room"
  under the picker and in the room; a private room's only for its owner); the owner's row (participant
  attribute `person` = owner) never gets Mute / Remove; owner rooms can be end-to-end encrypted too
  (`e2ee`: unlock, PBKDF2, E2EE as a private room); rooms are listed or not (`listed`: an unlisted
  one shows only to its owner, "Unlisted", and through its link). A new private room is unlisted
  unless "Show it in the room list for everyone" is ticked; the card switches it later
  (`{"private": "listed"}`). The picker uses the web page's words: Private · Encrypted / Private ·
  Open, Encrypted / Password / Open, Unlisted, Yours, and "Nobody in it" / "N people in it".
- Room links (2.7): `https://voice.entrosana.com/#games` (an owner room's name),
  `#annas-room-x0123456789` (a private room) or the older `#r=<id>`; the app sends the #part as
  `want` and chooses the room join.php names (a guest sees a private room only that way), else
  "That room is closed or no longer exists." Only a link's room is sent as `want` (as the web page;
  prefs `linkRoom`, kept across app starts for a guest), never a room merely remembered; logging out
  forgets it, so an unlisted room chosen while logged in drops out of the list.
- Google (Firebase) only while notifications are on (2.7, Gianson): the manifest switches FCM
  auto-init and analytics off, so starting the app registers nothing. Switching on fetches a
  token and turns auto-init on (Firebase keeps it); switching off (or a refused switch-on) turns it
  off, deletes the token and the Firebase installation. Phones updating with notifications on keep
  working (auto-init on at start); with them off, the first 2.7 start drops the old registration
  once (`notify` prefs `fcm27`, retried while `fcmDrop`).
- Test server (debug builds only): `./build.sh --debug-x86 -Psite=http://10.0.2.2:8791` points the
  app (join.php, notify.php, updates) at a bench; release builds are fixed to
  https://voice.entrosana.com. `src/debug/DebugHooks.kt` (`src/release` has empty stand-ins):
  `am start -n com.entrosana.voiceroom/.DebugJoinActivity --ez fake_voice true` sends a test sound
  instead of the emulator's silent microphone, `--ez selftest true` checks the key derivation on the
  device, and in a room the log (tag VoiceRoomDebug) shows every 3 s what arrives from whom.
- Updates: the app reads `https://voice.entrosana.com/download/version.json` (on start, at most every
  30 min, or via "Voice Room x.y · Check for updates" at the bottom) and offers a newer version.
  Published (2.16 and later): Update opens the download in the browser, and opening the download
  installs it. Until 2.15 the app installed it itself; Play Protect blocked 2.15 (commit 0dedeef).
  2.1 and older have no updater: install 2.2+ once by hand.
- **One-tap test version (this source; not published, owner 2026-11-23 «create task for one tap»,
  `UPDATES.md` way B):** the app installs its update itself again (`Updater.kt`): download with a
  progress bar, size and SHA-256 checked against version.json, then PackageInstaller, from Android 12 on
  without Android's "Update this app?" (`REQUEST_INSTALL_PACKAGES`, `UPDATE_PACKAGES_WITHOUT_USER_ACTION`,
  `setRequireUserAction`). Before the first update the card says what Android asks and opens its "install
  unknown apps" page for the app; back in the app the update goes on by itself (the request is kept ten
  minutes, also across Android 11 ending the app at that switch). After the install Android has ended the
  app; the new version posts "Voice Room was updated" (where notifications are allowed). Never in a room.
  What it is for: Play Protect's verdict on such a build, which needs the release build with the app's
  own key on an emulator with Google Play and on a phone (not done yet). `test/onetap.sh` runs an update
  between two debug builds on an emulator against a local bench (2026-11-23, without Google Play:
  Android 12 and 14 one tap and no question from Android once the permission is there, three taps the
  first time; Android 11 one tap more each time for Android's own question, and the app is ended at the
  permission switch and goes on by itself). The test build takes its version from the published one
  in `app/build.gradle.kts`: one versionCode above it and its name with "-onetap1" (2.18-onetap1 on
  2.18); the second build of an update test is `-Pvcode=<two above> -Pvname=<name>-onetap2`. The next
  release has to be above both once they are on a phone;
  `-Pupdates=download/onetap/` makes a build look in a folder of its own on the site, so that what lies
  there is offered to it alone. `publish.sh` refuses a build whose name has "test" or "onetap" in it.
  The site hands out only the addresses it has a rule for, and under `download/` those are six file
  names (`deploy/vps/nginx/voice.conf`; everything else is a 404, and the app then shows no update at
  all). So an update test on the live site needs, besides the two files in that folder, a rule for them
  on the server, for as long as the test runs and with the owner's OK like any change there:
  `location ~ ^/download/onetap/(VoiceRoom\.apk|version\.json)$ { add_header Cache-Control "no-cache"; include snippets/voice-headers.conf; }`
  beside the rule for `download/`, then `nginx -t` and a reload; taken out again with the folder.
  A file replaced on the server by hand can still be handed out in its old form for 30 seconds
  (`open_file_cache_valid`): a reload ends that, or wait half a minute before the next try.
  The download is asked for as the published app's browser link asks for it (`?v=<version name>`,
  `Updater.address`), so that a rule of the site that reads `?v=` sees one form from both.
- Not in the app: the owner's Mute/Remove buttons (the owner dashboard does that).

Build: `./build.sh` (release) · `./build.sh --debug-x86` (emulator).
Publish: `./publish.sh` uploads the APK, then version.json (apps update themselves).
Bump `versionCode` for every release; `-Pvcode=N` (and `-Pvname=NAME`) override it for updater tests.
Firebase CLI: `~/.local/share/firebase-cli/node_modules/.bin/firebase` (logged out;
`firebase login --no-localhost` again when the project needs changes).
Test: `test/smoke.sh` on e14's emulator, against a throwaway LiveKit dev
server in docker, never the live room. `src/debug/` (DebugJoinActivity,
cleartext) exists only in debug builds.
