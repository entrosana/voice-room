# bench/: the site's test bench (never the live rooms)

The site's real PHP under `php -S` on localhost:8790 with a voice-data of its own, and a throwaway LiveKit dev
server (keys `devkey`/`secret`) in docker. Until 2026-11-23 these scripts lived only in a session's temp folder
(gap analysis TR-1); they are the ones the deploys of 11-08 to 11-23 were tested with.

    bench/setup.sh            once: the LiveKit dev server (docker) and php -S on :8790
    bench/sync.sh             copy the repository's site/ and data/ into bench/www and bench/voice-data
    python3 -I bench/fixture.py   a known state: main password `mainpass`, owner Boss / `ownerpass`,
                              logins Anna / `annapw` and Ben / `benpw`, rooms Games `gamespw` and Lounge
    python3 -I bench/api_test.py  the server side: logins, rooms, private rooms, lockouts, owner actions
    NODE_PATH=~/browser-harness/node_modules node bench/e2e.js   the page in Chromium: joins, encryption both ways

Other scripts check one feature each (`lockout_test.py`, `plopgate.js`, `nsvol.js`, `optstest.js`, `e2eeowner.js`,
`nse2ee.js`, `mictrouble.js` ...). They write their pictures and logs into bench/ (ignored by git).
The native Windows app has its own bench on the `native-rust` branch (windows-rust/test/).

Rules: never point a test at voice.entrosana.com, never sign in there as owner (it alerts the owner's phone),
and never play or record audio through e14's sound devices (they carry call audio). The tests use fake
microphones and test tones only.
