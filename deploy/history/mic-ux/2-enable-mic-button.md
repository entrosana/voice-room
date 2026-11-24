# Change 2 — An in-room "Enable microphone" button (retry without rejoining)

**File:** `site/app.js` (+ one line of markup in `index.php`)
**Where:** the room UI; the retry calls the same `setMicrophoneEnabled(true)` the join path uses.

## Problem
Today the only recovery copy says "…and join again." Recovering a dismissed
permission prompt should not need a full rejoin. Browsers re-prompt for the mic on
a **user gesture** — a button click is exactly that gesture — so a one-click retry
inside the room is both easier and more likely to succeed than a rejoin.

## Apply

### 2a. Markup — add the button near the room message line in `index.php`

Place it next to wherever `roomMsg` is rendered. It stays hidden until needed:

```html
<button id="micRetry" type="button" hidden>Enable microphone</button>
```

### 2b. Wire it up in `app.js` (near the other room-control wiring)

```js
  // One-click mic retry: a click is a user gesture, so the browser may re-prompt
  // even after the permission was dismissed once. No rejoin needed.
  const micRetryBtn = $('micRetry');
  if (micRetryBtn) {
    micRetryBtn.addEventListener('click', async () => {
      const r = room;                 // the active Room (same ref the join path uses)
      if (!r) return;
      micRetryBtn.disabled = true;
      try {
        await r.localParticipant.setMicrophoneEnabled(true);
        await r.startAudio().catch(() => {});
        msg('roomMsg', '');
        showMicRetry(false);
      } catch (err) {
        msg('roomMsg', micErrorText(err), true);   // micErrorText from Change 1 (falls back to T.micDenied if 1 not applied)
      } finally {
        micRetryBtn.disabled = false;
      }
    });
  }

  // Show/hide the retry button.
  function showMicRetry(on) {
    if (micRetryBtn) micRetryBtn.hidden = !on;
  }
```

### 2c. Reveal the button whenever the mic fails

In the join `catch` block (the `msg('roomMsg', …)` line from Change 1), show the
button on failure and hide it on success:

```js
      msg('roomMsg', ok ? '' : micErrorText(err), !ok);
      showMicRetry(!ok);
```

If you did **not** apply Change 1, the minimal version is: in the existing catch at
line 858, change `msg('roomMsg', ok ? '' : T.micDenied, !ok);` to also call
`showMicRetry(!ok);` on the next line.

## Why this is safe
Adds one button and an event handler that calls the **same** LiveKit API already on
the join path. No new permissions, no server call beyond the mic enable itself.
The button is `hidden` by default, so nothing changes visually until a mic failure.
