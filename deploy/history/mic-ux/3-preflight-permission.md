# Change 3 — Pre-flight the mic permission on the join screen

**File:** `site/app.js` (+ optional guidance line in `index.php`)
**Where:** the join screen, before the user clicks Join.

## Problem
If the browser already has the mic set to **blocked** for this site, the current
flow lets the user fill in name + password, click Join, connect to the room, and
*then* fail silently — the vague message only appears after a wasted round-trip.
Checking the permission up front lets us warn (with padlock instructions) before
they join, instead of after.

## Apply

### 3a. Add the join-screen text key next to the others (around line 18)

```js
    micPreBlocked: "Your browser is blocking the microphone for this site. Click the padlock in the address bar, set Microphone to Allow, then join.",
```

### 3b. Pre-flight check — run it when the join screen is shown

`navigator.permissions.query` is not in every browser (Safari historically lacks the
`microphone` name), so guard it and fail open — never block Join on the check.

```js
  // Best-effort: warn before joining if the mic is already hard-blocked.
  // Never blocks Join — if the API is missing or throws, we say nothing and let join proceed.
  async function preflightMic() {
    try {
      if (!navigator.permissions || !navigator.permissions.query) return;
      const st = await navigator.permissions.query({ name: 'microphone' });
      const warn = () => msg('joinMsg', st.state === 'denied' ? T.micPreBlocked : '', st.state === 'denied');
      warn();
      st.onchange = warn;   // clear the warning live if they flip the padlock to Allow
    } catch (_) {
      /* permission API unsupported for 'microphone' — stay silent, let join proceed */
    }
  }
```

### 3c. Call it where the join screen becomes visible

Call `preflightMic();` at the point the join form is shown (e.g. at the end of the
init/show-join routine). If you're unsure where that is, calling it once near the end
of the IIFE's setup is fine — it only reads permission state and writes `joinMsg`.

```js
  preflightMic();
```

## Why this is safe
Read-only: `permissions.query` only *reads* the current permission; it never prompts
and never changes state. Wrapped in a try/catch that fails open, so a browser without
the `microphone` permission name is unaffected and Join is never blocked.
