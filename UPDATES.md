# Updates from inside the apps: the plan

Refined 2026-11-23 from the owner's raw plan. His goal: as uncomplicated for the user as necessary. The app
only says that an update exists; download and install start with your tap or click, nothing is loaded before.
And: «also make sure the updates will be synced automatically».

Nothing of this is deployed, and no updater is built yet: it comes after the Rust app 0.5.0. Prepared since
(2026-11-23, not live): the Rust app's own version file and its link on the room page.

## What is there already

| | Version file on the site | Looks for an update | Then |
|---|---|---|---|
| Android app (2.16 and later) | `download/version.json` (version, file, size, SHA-256), written by `android/publish.sh` right after the APK is up | by itself when it is opened outside a room, at most every 30 minutes; and when the version line is tapped | a card "Voice Room X is available" with Update. **Update opens the download in the phone's browser; opening the download lets Android install it**, as on the first install. Nothing is downloaded or installed by the app itself |
| Windows app (WebView2, 2.5.1) | `download/windows.json`, written by `windows/publish.sh` | only when asked: tray menu, or the page's "Get the app" line | download, size and SHA-256 checked, the EXE swapped, restart. Not signed: the site's security page says this catches a broken download, not a taken-over server |
| Windows app (Rust, 0.5.0) | `download/windows-native.json`, written by `windows-rust/publish.sh`: prepared, **not live** | no | nothing yet |

The two files for the apps that are out exist and are live. The Rust app gets one of its own, since the
owner's choice (2026-11-23) is to offer it beside the current Windows app, «as a second windows link beside
it»: `download/windows-native.json`, with the same fields as `windows.json`. That file, the page's third link
and two server rules are prepared and tested on the bench (`windows-rust/server/README.md`); nothing of it is
deployed. Publishing a new app version stays a deploy, as now.

**Why the Android app no longer installs its own update** (checked again on 2026-11-23, after `main` had moved):
until 2.15 it did what the raw plan describes (download in the app, SHA-256, Android's installer, the one-time
"install unknown apps" permission). Google Play Protect blocked 2.15 on the owner's phone as "Harmful app".
The trigger was not found: 2.13 and 2.14 had the same permission and installed. So 2.16 took out everything
that can look like a dropper, among it the permission to install apps (`android/.../Updater.kt` says so), and
passed Google's scan. Live today is 2.17.1 (the Android session's word; on GitHub `main` has 2.17-test, the
rest is committed on e14 and not pushed).

## Android: the raw plan against today's app

Steps 3 to 5 of the raw plan (the permission inside the app, the download inside the app, one tap on Android
12 and later) need exactly the permission that 2.16 took out. So there are two ways, and they exclude each
other:

**A. The browser installs it (what is live).** Update, the browser downloads, you open the download, Android
asks "Update?", done: three to four taps. Nothing in the app that Play Protect can read as a dropper. What
can still be made easier here, with the next Android build:
- the notice says the steps before you tap ("it downloads in your browser; open the download; Update");
- back in the app with the old version still there, it reminds you: "Open the download to finish";
- when something fails, the notice says why (no browser, no connection), as it does.

**B. The app installs it (the raw plan).** After the one-time permission, one tap on Android 12 and later,
a progress bar, the checksum checked. What that takes:
- the permission to install apps again, and one more (`UPDATE_PACKAGES_WITHOUT_USER_ACTION`, granted without
  asking). Android then skips its own question when the app updates itself and is built for a recent enough
  Android: today's build (target 34) qualifies up to Android 16; for Android 17 it must be built for 35;
- back from the settings page the update goes on by itself; the request is written down (which version,
  when; good for ten minutes), because Android 11 ends the app when that switch is turned (10 and 12 and
  later do not);
- the size checked as well as the SHA-256; a damaged download deleted and said so;
- after the install Android closes the app, because it replaces it while it runs; whether it can come back
  by itself is for the phone test, else a notification "Voice Room was updated" that opens it.
The risk: Play Protect again. If it blocks a version, nobody can install or update until another one
passes: the opposite of uncomplicated.

**Decided by the owner (2026-11-23): stay with A.** B, "one tap", is a task of its own (his words: «create
task for one tap»): an unpublished test version, in this order: register with Google first (see below; needed
from 2027 anyway, and a registered developer is the likeliest way for an app that installs its own updates to
be accepted, though nobody has promised that); then build B as a test version that is not published, and look
at Play Protect's verdict on the emulator with Google Play and on his phone, as e14 did for 2.16; then he
decides. Reason: the cause of 2.15's block is not known. 2.13 and 2.14 passed with the same permission, so B
may pass too, but a block costs more than three taps save.

Either way:
- **When something fails** the old version stays and the notice says why and what to do.
- **Android itself** takes an update only if it carries the same signing key as the installed app and is not
  older. A taken-over server can therefore not push anything; the SHA-256 in the version file is there to
  catch a broken download (way B).
- **Google's developer verification** (new, and nothing code can solve): from 2027 a certified Android phone
  installs and updates an app from outside the store only if its developer is registered with Google and the
  app's name and signing key are registered there. Otherwise the update fails unless the phone's owner has
  gone through Google's "advanced flow" once (developer options, restart, a day's wait). Today this is
  enforced in four countries and only for app stores; APKs from a website are announced for the months after
  January 2027, no date per country. Two ways to register: a free "limited distribution" account (no ID, up
  to 50 phones, each one enrolled by a link and a confirmation on the phone), or the full one (25 dollars,
  photo ID, proof of address). For a room of friends the free one may do. Only the owner can register. This
  holds for way A as for way B: the browser's install is an install too.

## Windows: what changes

The updater is built into the Rust app and reads that app's own file, `download/windows-native.json`. The
WebView2 app keeps the updater and the file it has: the two apps are offered side by side (the owner's choice,
2026-11-23), each with its own link on the room page.

1. **Looking:** by itself, at the start and every six hours, never in a room. (Today's Windows app looks only
   when asked: that is the part that was not automatic.)
2. **Notice:** the same words and button as on Android, in the join card and in the icon's menu. Nothing is
   loaded before the click.
3. **On the click:** download beside the EXE, check, swap (the running EXE is renamed, the new one put in its
   place), start the new one; it waits for the old one to quit and removes what was left. This is what the
   WebView2 app does today.
4. **Signature:** what is signed is the version file's content (version, file name, size, SHA-256), with a key
   whose public half is built into the app. The app takes an update only if the signature holds, the version is
   newer than its own, and size and SHA-256 fit. Signing the version file rather than the EXE covers the version
   too: a taken-over server can then neither push its own EXE nor hand out an old, weaker one as "new"; it can
   only hold updates back.
5. **Never in a room:** no notice there, and nothing is swapped while you are in one.
6. **No admin rights** when the EXE lies in a folder of yours. Best a plain one (`%LOCALAPPDATA%\VoiceRoom`,
   Downloads): where Windows' "controlled folder access" is switched on, an unsigned app may not change files
   in Documents or on the Desktop. Where the swap is not possible, the notice says so and nothing is changed.
7. **What our signature is not:** it is not a Windows code signature. Windows keeps treating the EXE as
   unsigned: a PC with "Smart App Control" on does not start it at all (that is so today, update or not). A
   file the app has downloaded itself carries no "from the internet" mark, so the SmartScreen question does not
   come up again at each update. A real code signature is a separate purchase: Microsoft's own service takes
   individuals only from the USA and Canada (organisations in the EU can), a certificate costs 150 to 300
   dollars a year with a hardware key.

**Built in the Rust app's 0.6.2 (2026-11-24), bench-proven, not yet run on Windows:** points 1 to 5 as
written (`windows-rust/src/app/update.rs`; the notice is a line above the join card with "Update", and the
icon's menu has "Check for updates" or "Update to Voice Room <version>"). The signature is Ed25519; the
signed text is "Voice Room native update", then version, file name, size and SHA-256, one per line. Point 6:
a swap that fails says so in the notice and leaves the program as it was (provoked on the bench only for a
download that is not the announced file). **It starts working once there is a key:** point 3 under "Needed
from the owner"; the steps are in `windows-rust/server/README.md`, "The update key".

## "Synced automatically"

Read as: nobody has to remember anything.

- The apps look by themselves (Android does; Windows will).
- A version file is only ever written by the publish script, from the very file it has just uploaded, and the
  script then compares the live address with it. So the notice, the file and its checksum cannot drift apart.
- The page's "Get the app" line and the security page read the same version files: two today, a third for
  the Rust app once it is published (the page shows its link only while that file is there).

If it meant something else (phone and PC always on the same version number; e14 and GitHub kept in step), that
is a different job: say which.

## Needed from the owner

1. Android: decided, A stays (above); it needs nothing but his word for the next publish. One tap (B) is
   queued as a test.
2. His word for each publish, as now; and for the second Windows link (three files of the page, a section on
   the security page, then the Rust app's first publish: `windows-rust/server/README.md`).
3. A signing key for Windows: made on e14, the private half in `pass` and used by `publish.sh` there, never on
   the server; the public half goes into the source.
4. A test on his phone and on his laptop: neither can be tested from a cloud session or on e14.
5. Google's registration for the Android app, before the announced months of 2027 reach his users' country:
   which of the two accounts, and doing it (it is his identity).
6. How Windows users get from the WebView2 app to the Rust app: **decided (2026-11-23), side by side**, «as a
   second windows link beside it». Each app keeps its own numbers (2.5.1, 0.5.0), its own EXE and its own
   version file; nobody is moved over by an update. What follows from it: users of today's app do not see the
   new link inside that app (it replaces the page's "Get the app" line with its own; they see it in a
   browser), and the security page needs a section for the Rust app before the link is shown. Still his to
   say: when the link goes live (after e14's build and his test on his PC), and whether the WebView2 app is
   dropped one day.

## Order

1. The Rust app's updater (new; testable on the bench with a version file of its own and a test key). It is
   the larger gain: today's Windows app neither looks by itself nor can tell a forged update from a real one.
2. Android, way A's wording, with the next Android build on e14.
3. Google's registration; then the queued task: way B, one tap, as a test version that is not published.
4. The second Windows link on the room page: prepared (`windows-rust/server/README.md`), live only on his word,
   after e14 has built 0.5.0 and he has tried it. It does not wait for the updater: until the Rust app has
   one, a newer version is fetched from the page again.

## Checked on the web (2026-11-23)

Read from the official pages where they could be reached; "AOSP" is Android's own source code.

- Update without Android's question, the conditions and the build targets per Android version (12: 29, 13: 30,
  14: 31, 15: 33, 16: 34, 17: 35); an app that came from a browser and updates itself qualifies:
  developer.android.com, `PackageInstaller.SessionParams#setRequireUserAction`; AOSP `PackageInstallerSession`.
- The permission switch ends the running app on Android 11 only: AOSP `StorageManagerService`, Android 10, 11
  and 12. After coming back, `canRequestPackageInstalls()` is the check; the settings page gives no answer back.
- Developer verification: developer.android.com/developer-verification (FAQ, full and limited distribution,
  the console guide) and its blog post on 2027; the failure an installer gets:
  `PackageInstaller#EXTRA_DEVELOPER_VERIFICATION_FAILURE_REASON`.
- Windows: a running EXE can be renamed, not overwritten (what the open updaters do); Smart App Control and the
  signing options: learn.microsoft.com (smartscreen-reputation, code-signing-options, artifact-signing).

Not confirmed: the date on which website APKs fall under the verification in a given country (only the window
from January 2027); whether the 25 dollars are paid once; whether the free account's limit is 50 or still 20
phones (Google's pages disagree); Microsoft's own word on the "from the internet" mark for a file an app
downloads itself (a secondary source says there is none).
