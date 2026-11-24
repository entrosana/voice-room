# Change 1 — Tell the user *why* the mic failed

**File:** `site/app.js`
**Where:** the join path, `catch` block at lines 850–859, plus the `T` text table (around line 18).

## Problem
When `setMicrophoneEnabled(true)` throws, the `catch (_)` discards `err.name` and
always shows the same line (`T.micDenied`). A denied permission, a missing device,
and a mic already in use by another app all collapse into one vague message, so the
user can't tell whether to click the padlock, plug in a mic, or close Zoom.

## Apply

### 1a. Add text keys next to `micDenied` (line 18)

Replace the single `micDenied:` line with these:

```js
    micDenied: "No microphone access, so the others can't hear you. Allow it in your browser settings and join again.",
    micNotFound: "No microphone found. Plug one in (or enable it in your system settings) and try again.",
    micInUse: "Your microphone is busy in another app (a call, a recorder). Close that app, then click Enable microphone.",
    micFailed: "The microphone could not start. Click Enable microphone to try again.",
```

### 1b. Branch on the error in the join path (lines 850–859)

Replace the whole `try { await r.localParticipant.setMicrophoneEnabled(true); } catch (_) { … }`
block with:

```js
    try {
      await r.localParticipant.setMicrophoneEnabled(true);
      msg('roomMsg', '');
    } catch (err) {
      let ok = false;
      if (mic) {   // the remembered microphone would not open: fall back to the default one
        delete r.options.audioCaptureDefaults.deviceId;
        try { await r.localParticipant.setMicrophoneEnabled(true); ok = true; } catch (_) { /* handled below */ }
      }
      msg('roomMsg', ok ? '' : micErrorText(err), !ok);
    }
```

### 1c. Add the classifier helper (put it just above the join function)

```js
  // Map a getUserMedia / LiveKit mic error to the clearest user-facing line.
  function micErrorText(err) {
    const name = (err && (err.name || err.code)) || '';
    if (name === 'NotAllowedError' || name === 'SecurityError') return T.micDenied;   // permission blocked
    if (name === 'NotFoundError' || name === 'OverconstrainedError') return T.micNotFound;
    if (name === 'NotReadableError' || name === 'AbortError') return T.micInUse;       // device held by another app
    return T.micFailed;
  }
```

## Why this is safe
Pure client-side UX. No header, CSP, token, or server change. The permission model
is unchanged — this only improves which sentence the user reads after a failure.
