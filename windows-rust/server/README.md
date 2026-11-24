# server/: what the native app needs on the site

Three changes. The first two are kept as scripts that put them into a copy of the site (a second run changes
nothing); the third is a branch of its own on top of `main`.
`site/` itself is shared with other work and is what gets deployed, so a change goes into it only when the
owner has said to deploy it.

| | Script | What | State |
|---|---|---|---|
| 1 | `owner-app-data.py` | the owner dashboard as data, for the app's own dashboard | live since 2026-11-23 |
| 2 | `native-download.py`, with `../publish.sh` | the native app as a second Windows link on the room page | live since 2026-11-23, 18:10, published from e14 (`../HANDOFF.md`); from 0.7.0 `publish.sh` signs the version file |
| 3 | the branch `web-speaker-keys` (pull request 4 against `main`) | the page's loudspeaker list and its keys M and space bar | **not live**: written 2026-11-24, tested on the bench only |

Since 2026-11-24, about 20:30, the site runs on a rented machine at Infomaniak (`ssh voicehost` on e14) and no
longer on Metanet. What is written below about 2026-11-23 names the host of that day (`metanet`); the commands
are a record of what was done, not ones to run again as they stand.

## 1. The owner dashboard as data (`owner-app-data.py`)

The native app draws the owner dashboard itself. For that the site must hand the dashboard out as data.
`owner-app-data.py` adds exactly that to a copy of `site/switch.php` (the page behind `/owner`):

- A request with the header `X-Voice-Room-App` gets JSON instead of the page: a GET everything the dashboard
  shows (in the page's own words), a POST of one of the page's own forms the message the page would show after it.
- The sign-in is the owner cookie, as for the page. Without it: 401. The same-origin check of the forms is untouched
  (a request with a foreign `Origin` gets 403, as before).
- A web page on another site cannot send that header without this server's say, which it never gives. Without
  the header everything is as before: the page itself is not touched (checked on the bench: same HTML, the
  forms still redirect).

**State: live since 2026-11-23, 11:28 (10:28:49 UTC), on the owner's «Deploy it».** `site/switch.php` in the
working tree carries the change and is the file that is live (same md5); it is not committed. The file that was
live before is in `archive/pre-dashdata-20261123-1128/switch.php` (to go back: put that file in place the same
way, upload beside it, compare, `php -l`, move).

How it was put there (only this one file, not `voice-room deploy`, which pushes everything):

    python3 -I windows-rust/server/owner-app-data.py site/switch.php && php -l site/switch.php
    rsync -t --chmod=F644 site/switch.php metanet:tmp/switch.php.new     # then: same md5 there as here?
    ssh -n metanet 'php -l ~/tmp/switch.php.new && mv -f ~/tmp/switch.php.new ~/voice.entrosana.com/switch.php'

Checked before: the live file was the repository's (md5), all rooms were empty, the web dashboard's HTML is the
same with and without the change (bench, signed in and signed out, byte for byte), and the new data code ran on
the server against the real data (a one-off script printing only field names and counts, removed again).
Checked after, without signing in as owner: with the header and no sign-in the site answers 401 `{"error":"login"}`
as JSON; the web sign-in page is byte for byte as before; the room page and the room list answer; `voice-guard
check` passes; the rooms were still empty. **Not checked live:** the signed-in answer through the web server's
own PHP (a sign-in as owner from here would have rung the owner's phone). A site without the change makes the
app's card say so and offer the browser.

Tested on the bench: 401 without sign-in; data with it; new room, refused name, new personal link (shown once),
wrong current password, passwords that differ, foreign Origin 403, the page's own form still 303; and by clicks in
the native app (see ../RESULT.md).

## 2. The native app as a second Windows link (`native-download.py`, `../publish.sh`)

The owner's choice (2026-11-23), asked how the room page should offer the native app: «as a second windows link
beside it». The page's line then reads:

    Get the app: Android 2.17.1 · Windows 2.5.1 · Windows native 0.5.0

`native-download.py path/to/site` changes three files of a copy of the site:

- `index.php`: after "Windows" a second link, "Windows native <version>", to `download/VoiceRoomNative.exe`.
  **It is shown only while `download/windows-native.json` names a version.** Without that file, or with a
  broken one, the page is as today. So the page's change and the app's publishing are two separate steps, and
  the link is taken off again by removing one file.
- `.htaccess` (two lines): `download/VoiceRoomNative.exe` and `download/windows-native.json` may be fetched
  (every address the site does not name answers 404), and they are never handed out from a cache, as the
  other two apps and their version files.
- `style.css`: a link in that line is never broken in two. With three links the line takes two rows at the
  card's width (470 px in the app's window, and on a phone); it breaks between the links.

`../publish.sh` is the other half, the twin of `windows/publish.sh`: it uploads `dist/VoiceRoomNative.exe`, then
writes `download/windows-native.json` from that very file (`{"version", "exe", "sha256", "size"}`, the fields
the WebView2 app's `windows.json` has, and from 0.7.0 `"sig"`, the signature the app's updater asks for: "The
update key" below), and compares what the site hands out with what it uploaded. It builds nothing, and it refuses an EXE whose version details
are not `Cargo.toml`'s version. `./publish.sh --dry` only prints what it would publish.

**State: live since 2026-11-23, 18:10** (the session on e14 applied the script to the live tree and published
0.5.0 on the owner's «pub now»; `../HANDOFF.md`). What follows is how it was tested before that.

Tested, in the cloud session, against copies of `main`'s files (f842140):

- The script: only the lines above change (diff read), `php -l` is clean, a second and a third run change no
  byte, a file that is not there is reported and the script ends with 1. It changes a file only if each line
  it looks for is there exactly once; otherwise it stops and names the line. **Not tested against e14's
  `main` (fb68291, not on GitHub) or the live files themselves.**
- The page as PHP renders it: without the version file two links, as today; with it the third,
  `download/VoiceRoomNative.exe?v=0.5.0`; a cut-off file, an empty one, one whose version is not a version:
  two links; file removed: two links again. No warning from PHP in any of them.
- In a browser on the bench (Chromium, 470 and 360 px wide, dark): two rows, the break between two links,
  nothing runs over the side.
- The two server rules by their patterns only (the six names that must match do, eleven near-misses do not).
  **There is no Apache in the cloud session:** after the deploy, look at both addresses with `curl -sI`.
- `publish.sh --dry` with stand-in files: no EXE (refused), an EXE that says 0.4.0.0 or 10.5.0.0 (refused),
  one that says 0.5.0.0 (prints the version file). Its version test was also run against version details
  compiled by `llvm-rc` from the very script `../build.rs` writes: "0.5.0.0" is found as a line of its own.
- **Not tested: the upload itself.** A cloud session never touches the live site. Its lines are those of
  `windows/publish.sh`, which has published the current app, with the two file names changed.

### Going live: on e14, each step on the owner's word

1. **The EXE:** build, Wine checks and package as `../HANDOFF.md` says, then the owner's test on his PC. The
   link offers the app to everyone who opens the room page; it should be the version he has tried.
2. **The security page** (`site/security.php`, the other session's file): it lists each app with version,
   file, size, SHA-256 and what the app does and keeps. The native app needs its section there before the link
   is shown. A proposal is below.
3. **The page:** in the tree whose files are the live ones (`~/voice-room`; `~/voice-metanet` is a link to it), **never in a worktree of this
   branch**: this branch's own `site/` is `native-rust`'s, older than what is live, and the script changes
   those old files just as readily. Deploying them would take the live page back. First check that the three
   live files are that tree's (md5, as it was done for `switch.php`). Then, there, with the script from the
   worktree:

       python3 -I ../<worktree>/windows-rust/server/native-download.py site && php -l site/index.php

   and the single-file deploy for each of the three (rsync to a temporary name, compare md5, `mv`; for
   `index.php` with `php -l` on the server before the `mv`): `.htaccess` and `style.css` first, `index.php`
   last. Nothing changes for a visitor yet, because the version file is not there.
4. **The app:** `./publish.sh --dry`, read it, then `./publish.sh`. From that moment the link is shown.
5. **Look**, signed out: the room page has three links; `curl -sI` on
   `https://voice.entrosana.com/download/VoiceRoomNative.exe` and `…/download/windows-native.json` answers 200
   with `Cache-Control: no-cache`; `…/download/voiceroom-cli.exe` answers 404.

**To take the link off again:** remove `download/windows-native.json` on the server (apps that look for
updates then find none and stay as they are).

### The update key (from 0.7.0): once, on e14, on the owner's word

From 0.7.0 the app takes an update only if `download/windows-native.json` carries a signature (`"sig"`) over
its version, file name, size and SHA-256, made with the key whose public half is compiled into the app
(`../update-key.pub`). The site alone can then not make an app run something: whoever changes the EXE or
the version file on the server lacks the key. Without a line in `update-key.pub` a build takes no update, and
`publish.sh` publishes the version file unsigned, as before.

1. Make the key (the two commands stand in `../update-key.pub`): the private half goes straight into `pass`
   (`voice-room/native-update-key`) and nowhere else; the public half becomes the one line of that file.
   Commit the file. **Keep the `pass` entry in the vault's backup:** with the key lost, no installed app can
   be updated any more (they trust the key they were built with), and each user fetches the next version by hand.
2. Build the EXE after that (the key is compiled in) and publish with `./publish.sh` as before: it signs with
   the key from `pass`, checks the signature, and refuses an EXE that does not carry that key or a key
   whose public half is not the file's.
3. The first version with a key reaches people by hand, like every version so far; from the next one on the
   app offers it itself.

Not proven: the swap of the running EXE on Windows (written as the WebView2 app does it; on the bench it is
proven with the Linux program: `../test/updaterun.sh`). The link is gone with the
next page load; the EXE can stay or go.

### What the owner should know before he says yes

- **Users of today's Windows app do not see the new link inside that app.** It replaces the whole "Get the app"
  line with its own "Voice Room for Windows 2.5.1 · Check for updates" (`windows/main.go`, the script it puts
  into the page). They see the link in a browser. Telling them inside the app takes a new version of that
  app. The Android app does not show that line at all.
- **The native app updates itself from 0.7.0 on, once it has a key** (`../../UPDATES.md`, and "The update
  key" below). Versions before that, and a build without a key, are replaced by hand: fetched from the page
  again and put in the old one's place.
- **Not code-signed**, like the current app: SmartScreen asks at the first start (More info, Run anyway); a PC
  with Smart App Control switched on does not start it at all.
- **Side by side:** the two apps have names of their own for the EXE, the folder under `%LOCALAPPDATA%`
  (`VoiceRoom`, `VoiceRoomNative`), the icon in the notification area and the "Start with Windows" entry.
  With both running, each would show its own join notification (not tried).
- **The link's words** are `LABEL` in the script ("Windows native"); the version follows by itself.
- **The app's log** (`voiceroom-native-log.txt`) is added to at every start and has no upper limit yet. Small
  (a few lines per call), but worth a limit before many people have the app.

### Proposal for the security page: "Windows native app (EXE)"

Not put into `site/security.php` from here: that file is being worked on in another session. Each sentence is
taken from this app's code (named in brackets), so whoever adds it can check it. `$nat = $json('windows-native.json')`
gives version, size and SHA-256 as `$exe` does for the current app; the section should be shown only while
that file names a version, as the link is.

> **Windows native app (EXE)**
>
> A second Windows app, offered beside the one above. It is a program of its own with no browser engine in
> it: it draws its window itself and speaks to this site and to the media server directly, with LiveKit's
> library and WebRTC built in. The two apps can be used side by side.
>
> **Download.** Version, file `VoiceRoomNative.exe` with its size, SHA-256; needs Windows 10 or 11, 64-bit.
> From this site only. It is not code-signed, which is why Windows SmartScreen warns on the first start (More
> info, then Run anyway); a PC with Smart App Control switched on does not start it. There is no installer
> and it needs no administrator rights: it runs from where you saved it, as your user.
>
> **What it does.** It talks to voice.entrosana.com (joining, rooms, login, the owner's dashboard) and to the
> media server this site names, and to nothing else. It uses the microphone and the loudspeakers; it has no
> part that opens a camera or the screen. The links in it (this page, the mail address, entrosana.com, and in
> the owner's dashboard LiveKit's console) open in your default browser. [`src/api.rs`, `src/app/session.rs`,
> `src/app/ui.rs`, `src/app/ui/dash.rs`; the only addresses in the source are this site's and those links]
>
> **Tray and notifications.** As the Windows app above: closing the window keeps it in the notification area,
> after leaving the room. From there it shows a Windows notification when someone joins. It hears of joins
> through the same direct, encrypted stream from this server (TLS on port 50443); while that stream is down it
> asks the server every 30 seconds instead. Once a minute it asks who is in the room, for the icon's tooltip.
> Both use the proof of your last join. The icon's menu: Open Voice Room, Notify me when someone joins, Start
> with Windows, Quit Voice Room. [`src/app/watch.rs`, `src/app/tray.rs`]
>
> **On the computer.** Everything it keeps is under `%LOCALAPPDATA%\VoiceRoomNative`: `settings.json` (device
> ID, name, room, microphone, noise suppression, volume, sound quality) and `account.json` (your login when
> “Remember me” is ticked, for the owner also the dashboard's sign-in, the proof of your last join, the
> notification switch). Never a password. It also writes a log, `voiceroom-native-log.txt`, beside the program
> where that folder can be written, else in that folder: what the app did (sound devices, rooms joined,
> errors). “Start with Windows” is off until you tick it; it then adds an entry named `VoiceRoomNative` under
> your user's Run key in the registry. [`src/app/settings.rs`, `src/app/session.rs` (`Kept`), `src/app/main.rs`
> (`start_log`), `src/app/tray.rs`]
>
> **Updates.** It does not update itself yet: a newer version is fetched here and put in the old one's place.
>
> **Check it yourself.** `Get-FileHash .\VoiceRoomNative.exe -Algorithm SHA256`; the same "same server" note
> as for the other app.

On the log: the app's own lines were searched for passwords, tokens, cookies and the proof of the last join
(2026-11-23): none is written. LiveKit's library sends the join token as a header, not in the address, and no
warning of its that was found prints it. The sound engine's errors and LiveKit's warnings go into the log as
they come.

## 3. The page's loudspeaker list and keys (the branch `web-speaker-keys`)

What 0.7.0 has, the page gets too (the owner, 2026-11-24: «Do loudspeaker choice … keyboard shortcuts push to
talk»): "Your loudspeaker" in Options under the microphone, and in the room M to mute and unmute and the
space bar to talk while held: `site/index.php`, `site/app.js`, `bench/keysout.js` (39 checks;
`bench/optstest.js` passes unchanged), `README.md`, with `main` up to 161ee08 (contacts and calls) merged in,
and the Android app's keys beside them (`../HANDOFF.md`, top, point 5). They are the branch
`web-speaker-keys` on GitHub, pushed on the owner's word (2026-11-24), with the draft pull request
https://github.com/entrosana/voice-room/pull/4 against `main`. (Until that word they were kept in this
folder as a patch; that file is gone again, the branch is the one place.)

**State: not live, not deployed, and tested in Chromium on the bench only.** Not tested: Firefox and Safari
(the list hides itself where a browser does not name its loudspeakers; the space bar on a clicked button is
taken back by giving the keyboard to the page, which does not depend on how a browser presses buttons), a
phone (no keyboard; the list follows the same rule), a real second loudspeaker (the bench's are Chromium's
made-up ones: what is checked is each voice's `sinkId`, not sound).

Going live is `site/index.php` and `site/app.js` by the single-file deploy, on the owner's word, from the tree
whose files are the live ones. `index.php` is changed in two places only (the loudspeaker row after the
microphone row; the Mute button's `title` and `aria-keyshortcuts`): if the live file has moved on from
`main`, carry those two over by hand.

