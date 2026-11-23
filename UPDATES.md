# Updates from inside the apps: the plan

Refined 2026-11-23 from the owner's raw plan. His goal: as uncomplicated for the user as necessary. The app
only says that an update exists; download and install start with your tap or click, nothing is loaded before.
And: «also make sure the updates will be synced automatically».

Nothing of this is built or deployed yet. It comes after the Rust app 0.5.0.

## What is there already

| | Version file on the site | Looks for an update | Then |
|---|---|---|---|
| Android app | `download/version.json` (version, file, size, SHA-256), written by `android/publish.sh` right after the APK is up | by itself when it comes to the front, at most every 30 minutes, never in a room; and when the version line is tapped | a card "Voice Room X is available" with Update; the settings page for the one-time permission, then "tap Update again"; download with a percentage; SHA-256 checked; Android's own "Update?" question |
| Windows app (WebView2, 2.5.1) | `download/windows.json`, written by `windows/publish.sh` | only when asked: tray menu, or the page's "Get the app" line | download, size and SHA-256 checked, the EXE swapped, restart. Not signed: the site's security page says this catches a broken download, not a taken-over server |
| Windows app (Rust, 0.5.0) | none | no | nothing yet |

So the version files exist and are live: **the plan needs no new file on the site** and no deploy of its own.
Publishing a new app version stays a deploy, as now.

One finding on the way: the Android app on GitHub is 2.13 and has no birds; the owner's phone shows birds, so
it runs a newer build from e14's uncommitted work. The Android steps below have to be made there.

## Android: what changes

1. **Version file:** stays as it is.
2. **Notice:** as it is.
3. **Permission, once:** the card says what Android will ask and has the button to the right settings page (it
   has). New: back in the app the update goes on by itself, no second tap. And the request is written down
   (which version, when; good for ten minutes), because Android 11 ends the app when that switch is turned
   (10 and 12 and later do not): at the next start it goes on by itself, unless you are in a room by then.
4. **Download:** a progress bar; the size is checked as well as the SHA-256; a damaged download is deleted and
   said so.
5. **Taps:** on Android 12 and later your tap in the app can be the only one. Android allows that when the app
   updates itself, has the one-time permission, declares one more permission in its manifest
   (`UPDATE_PACKAGES_WITHOUT_USER_ACTION`, granted without asking) and is built for a recent enough Android:
   today's build (target 34) qualifies up to Android 16; for Android 17 the app has to be built for 35, or
   Android asks again. Older phones, and every case where Android decides otherwise, get Android's own "Update?"
   question as today: one tap more, nothing breaks.
6. **After the install** Android closes the app, because it replaces it while it runs. Whether it can come back
   by itself is for the phone test; if not, a notification "Voice Room was updated" that opens it.
7. **When something fails** the old version stays and the card says why and what to do: not allowed (the button
   again), no connection or broken off (Try again), damaged download, not enough room, refused by Android (its
   own reason: another signing key, an older version, or from 2027 "developer not verified", see 8).
8. **Google's developer verification** (new, and not in the raw plan's reach to solve in code): from 2027 a
   certified Android phone installs and updates an app from outside the store only if its developer is
   registered with Google and the app's name and signing key are registered there. Otherwise the update fails
   unless the phone's owner has gone through Google's "advanced flow" once (developer options, restart, a day's
   wait). Today this is enforced in four countries and only for app stores; APKs from a website are announced
   for the months after January 2027, no date per country. Two ways to register: a free "limited distribution"
   account (no ID, up to 50 phones, each one enrolled by a link and a confirmation on the phone), or the full
   one (25 dollars, photo ID, proof of address). For a room of friends the free one may do. Only the owner can
   register. The app should know this failure and say what it is.

Why no signature of our own on Android: Android itself takes an update only if it carries the same signing key
as the installed app and is not older. A taken-over server can therefore not push anything; the SHA-256 is
there to catch a broken download early.

## Windows: what changes

The updater is built into the Rust app, which is to replace the WebView2 app; the WebView2 app keeps the one it
has.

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

## "Synced automatically"

Read as: nobody has to remember anything.

- The apps look by themselves (Android does; Windows will).
- A version file is only ever written by the publish script, from the very file it has just uploaded, and the
  script then compares the live address with it. So the notice, the file and its checksum cannot drift apart.
- The page's "Get the app" line and the security page read the same two version files.

If it meant something else (phone and PC always on the same version number; e14 and GitHub kept in step), that
is a different job: say which.

## Needed from the owner

1. His word for each publish, as now. Nothing else on the site changes.
2. A signing key for Windows: made on e14, the private half in `pass` and used by `publish.sh` there, never on
   the server; the public half goes into the source.
3. A test on his phone and on his laptop: neither can be tested from a cloud session or on e14.
4. Google's registration for the Android app, before the announced months of 2027 reach his users' country:
   which of the two accounts, and doing it (it is his identity).
5. A decision: how Windows users get from the WebView2 app to the Rust app. Its version is 0.5.0, the WebView2
   app's 2.5.1, and that app only takes a higher number from `windows.json`. Either the Rust app takes over the
   numbering (3.0) and that file, and the old app updates itself into the new one; or the two stay side by side
   with a file each until he says so.

## Order

1. Android, on e14 (steps 3 to 7; small, the updater is there).
2. The Rust app's updater (new; testable on the bench with a version file of its own and a test key).
3. The change-over from the WebView2 app.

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
