# Voice Room native (Rust): as the web app. Definition of done

Done means every line is ticked. **Bench**: the web page and the Rust app in the same test room
(`test/`, never the live rooms). **PC**: the owner's Windows laptop, read from the app's log.

| # | The Rust app | Checked by | State (2026-11-23) |
|---|---|---|---|
| 1 | Rings move as the page's: a look every 33 ms (median within 2 ms), movement per second within 10 %, both in step (correlation 0.9 or more) | bench: `test/reactrun.sh` | ✔ bench: 33 ms, 1.04 against 1.08, 0.96. PC: open (log line "rings: … a second") |
| 2 | Your own ring, the whistle test and Strong get your microphone's real sound, at 48, 32 or 16 kHz; WebRTC's own echo canceller, never Windows' 16 kHz one | unit tests; PC log: "echo cancellation Software", "at 48 kHz" | ✔ tests. PC: open |
| 3 | Birds: the page's whistle rule and flock, number for number (3 looks, 92 %, -62 dB; 3 birds at once, 150 ms apart, 22 at most, there within 0.1 s) | unit tests; bench picture | ✔ (the page's quicker rule itself is not live yet) |
| 4 | Noise suppression Off / Standard / Strong and the volume slider do what the page's do | unit tests; level measured on the bench | ✔ Strong at 48, 32, 16 kHz. Volume: as measured for 0.4.0 |
| 5 | Mic quality changes at once and steps down on a weak connection (24 / 48 / 96 to 16 / 24 / 48 kbit/s, back after 15 s), in the page's words | bench: bitrate sent | ☐ today: from the next join, no step-down |
| 6 | Every box of the join card, the room, Options, login, account and private room sits within 1 px of the page's at 470 x 880, dark and light | bench: `test/layout.sh` (the page's own boxes against the window's) | ✔ bench: all parts within 1 px, both looks (0.4.0: 43 parts off, up to 13 px). Not covered: the owner dashboard, the pop-up lists. PC: Calibri in place of Carlito |
| 7 | The same words everywhere: labels, notes, messages | lists from `site/` against the app's | ☐ spot-checked only |
| 8 | Logins and rooms work as on the page: general, individual, owner; rooms with a password, private and end-to-end encrypted rooms; mute and remove | bench: `test/rusttest.js` (28 checks), `test/drive.sh` | ✔ 28 of 28 again; join by clicks and typing again. The click-through of login, account, private room and moderation: as done for 0.3.0 |
| 9 | Join and leave plop with the microphone silent meanwhile; "Tell me when someone joins" | bench, Wine; PC | ☐ passed for 0.4.0 (bench, Wine); PC: open |
| 10 | Nothing the page offers is missing | walk through the page, card by card | ☐ known: updates from inside the app |

**Differences that stay, on purpose:** the words "native rust build" beside the title and under the Join
button (where the page says "Get the app"); questions stand in the card where a browser opens a dialog; a
personal link is pasted into the login's name field; notifications are Windows' own, so the card has no
browser-permission note.

**Before it is called done:** `cargo test --bin voiceroom` passes; lines 1 to 10 are ticked on the bench; the
Windows EXE is built and passes the Wine checks; the owner's PC log confirms lines 1, 2 and 9.
