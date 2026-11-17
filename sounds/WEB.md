# Plop on the web room page (for the Functions session's batch)

Owner, 2026-11-17: «create plopp sound for some one joining», «use this as plop sound», «play it in
reverse when someone leaves», «keep it high quality». Android 2.9 does this natively (VoiceService
`sfx*`); this is the same for the web page, and with it the Windows app, which shows the page.

Files (made by `make.py` from the owner's `source-Pop_or_plop_626465.wav`; 44.1 kHz 16-bit stereo PCM,
258 ms, peak -2.2 dBFS, no resampling or compression):

- `plopp-join.wav`: the pop, from 5 ms before its attack
- `plopp-leave.wav`: the same backwards

To ship them: copy both to `site/`, add `plopp-join\.wav|plopp-leave\.wav` to the allowlist line in
`site/.htaccess` and both files to the rsync list in `voice-room deploy`. The CSP needs no change
(`connect-src 'self'` covers the fetch).

app.js, next to `let actx` (the AudioContext the Join tap starts):

```js
  // The plop when someone joins the room you are in, and the same plop backwards when someone leaves
  // (owner 2026-11-17). /plopp-join.wav and /plopp-leave.wav (sounds/make.py), decoded once into actx.
  const sfx = { join: null, leave: null, last: 0, quietUntil: 0, loading: null };
  function sfxLoad() {
    if (sfx.loading || !actx) return;
    const get = (u) => fetch(u).then((r) => r.arrayBuffer()).then((b) => actx.decodeAudioData(b));
    sfx.loading = Promise.all([get('/plopp-join.wav'), get('/plopp-leave.wav')])
      .then(([j, l]) => { sfx.join = j; sfx.leave = l; })
      .catch(() => { sfx.loading = null; });
  }
  // one plop at a time; quiet while the room fills in right after connecting or reconnecting
  function sfxPlay(which) {
    const now = performance.now();
    if (!actx || !sfx[which] || now < sfx.quietUntil || now - sfx.last < 700) return;
    sfx.last = now;
    const src = actx.createBufferSource();
    src.buffer = sfx[which];
    const g = actx.createGain();
    g.gain.value = 0.6;
    src.connect(g).connect(actx.destination);
    src.start();
  }
```

Where the room is connected (after `r.connect(...)` resolves):

```js
    sfx.quietUntil = performance.now() + 1500;
    sfxLoad();
```

The room events:

```js
      .on(E.ParticipantConnected, () => { sfxPlay('join'); render(); })
      .on(E.ParticipantDisconnected, () => { sfxPlay('leave'); render(); })
      .on(E.Reconnected, () => { sfx.quietUntil = performance.now() + 2000; setStatus(T.connected, true); })
```

Same rules as the app: only remote people trigger it (LiveKit sends these events for others only),
nothing during the first 1.5 s after connecting (2 s after a reconnect), at most one plop per 0.7 s,
at 0.6 of full level. Push notifications in browsers keep the system sound: browsers have no way to
set a notification's sound.
