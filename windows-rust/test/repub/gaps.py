# Per republish: how long the listener heard no real voice of the talker. The talker's microphone is a steady tone
# (-11 dBFS, no silent stretch anywhere in the file); the listener's mix is everything it plays, old and new track
# together, in 10 ms blocks on the audio clock.
#   silent   = blocks of the mix below -50 dBFS near the republish
#   concealed= what the listener's decoders made up (packet loss concealment of the old track, not silence) meanwhile
#   delay    = the bench's mouth-to-ear delay, from mute marks (silence frames keep flowing: nothing is concealed)
#   no real voice = from the old track's last real sound (talker's stop + delay) to the new track's first sound
import json, statistics, sys

d = json.load(open(sys.argv[1]))
if "fatal" in d:
    sys.exit("run failed: " + d["fatal"])
print("client", d["version"], "errors", d["errors"] or "none")
off = d["clock"]["epoch"] - d["clock"]["ctx"]  # audio clock (ms) to wall clock (ms), via getOutputTimestamp
blocks = [(t + off, r) for t, r in d["blocks"]]
tl = d["talker"]
recv = {e["sid"]: e["receiver"] for e in d["listener"] if e["what"] == "subscribed"}

def first(after, loud, within=1500):
    for t, r in blocks:
        if after <= t <= after + within and (r >= 0.003) == loud:
            return t
    return None

# the delay: mute -> the mix goes quiet, unmute -> it sounds again
offs, ons = [], []
for i, e in enumerate(tl):
    if e["what"] == "mute":
        q = first(e["t"], False)
        if q: offs.append(q - e["t"])
    if e["what"] == "unmute":
        l = first(e["t"], True)
        if l: ons.append(l - e["t"])
print(f"mouth-to-ear on the bench: mute heard after {', '.join(f'{x:.0f}' for x in offs)} ms; unmute after {', '.join(f'{x:.0f}' for x in ons)} ms")
delay = statistics.median(offs) if offs else 0.0

def concealed(rx, a, b):
    # made-up samples that are not silence, on receiver rx between wall times a and b, in ms (48 kHz)
    # counters are per SSRC: a receiver that takes a new track starts them again from zero
    if rx is None or rx >= len(d["rstats"]):
        return 0.0
    a_rows = d["rstats"][rx]
    prev = next((r for r in reversed(a_rows) if r[0] < a), None)
    total = 0.0
    for r in (x for x in a_rows if a <= x[0] <= b):
        if prev is not None and prev[5] == r[5]:
            total += (r[2] - prev[2]) - (r[3] - prev[3])
        else:
            total += r[2] - r[3]
        prev = r
    return total / 48.0

rows = {"break": [], "make": []}
for i, e in enumerate(tl):
    if e["what"] != "start":
        continue
    pub = next((x for x in tl[i + 1:] if x["what"] == "published"), None)
    down = next((x for x in tl[i + 1:] if x["what"] == "unpublished"), None)
    win = [(t, r) for t, r in blocks if e["t"] - 300 <= t <= e["t"] + 2500]
    quiet = [t for t, r in win if r < 0.003]
    silent = (quiet[-1] + 10 - quiet[0]) if quiet else 0.0
    old_rx, new_rx = recv.get(e["old"]), recv.get(pub["sid"]) if pub else None
    made_up = concealed(old_rx, e["t"], e["t"] + 1500) + (concealed(new_rx, e["t"], e["t"] + 1500) if new_rx != old_rx else 0.0)
    line = (f'{e["order"]:5} RED {"on " if e["red"] else "off"}  silent {silent:3.0f} ms, made up {made_up:3.0f} ms'
            f' | talker: published after {pub["t"] - e["t"]:3.0f} ms, unpublished after {down["t"] - e["t"]:3.0f} ms')
    if e["order"] == "break":
        back = first(e["t"] + 1, True) if not quiet else None
        back = (quiet[-1] + 10) if quiet else back
        # the old track's sound stops at the talker between the start and the end of unpublishTrack
        lo, hi = back - (down["t"] + delay), back - (e["t"] + delay)
        rows["break"].append((silent, made_up, lo, hi, back - e["t"]))
        line += f' | voice back {back - e["t"]:3.0f} ms after the start; no real voice {max(lo, 0):3.0f} to {hi:3.0f} ms'
    else:
        rows["make"].append((silent, made_up))
    print(line)
for k, r in rows.items():
    if not r:
        continue
    s = [x[0] for x in r]; m = [x[1] for x in r]
    out = f"{k:5} n={len(r)}: silent median {statistics.median(s):3.0f} ms (max {max(s):3.0f}), made up median {statistics.median(m):3.0f} ms (max {max(m):3.0f})"
    if k == "break":
        lo = [x[2] for x in r]; hi = [x[3] for x in r]; b = [x[4] for x in r]
        out += f"; voice back median {statistics.median(b):3.0f} ms; no real voice median {max(statistics.median(lo), 0):3.0f} to {statistics.median(hi):3.0f} ms (max {max(hi):3.0f})"
    print(out)
