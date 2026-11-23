# The coarse test (20 ms blocks, tone holds > 35 % of the block's energy) on the keyless recordings: how often does
# it fire, at which frequencies, and how sine-like is the block then (share of energy a sine explains, amplitude)?
import glob, math, struct, sys
freqs = [440.0, 880.0, 1000.0, 1320.0, 1700.0]
hits = {f: [] for f in freqs}; blocks = 0; files = 0
for path in sorted(glob.glob(sys.argv[1])):
    raw = open(path, 'rb').read(); n = len(raw) // 2
    x = [v / 32768.0 for v in struct.unpack('<%dh' % n, raw[:n * 2])]
    files += 1
    for b in range(0, n - 960, 960):
        w = x[b:b + 960]; e = sum(v * v for v in w)
        if e / 960 < 1e-5: continue
        blocks += 1
        for f in freqs:
            a = sum(v * math.sin(2 * math.pi * f * i / 48000) for i, v in enumerate(w)) * 2 / 960
            c = sum(v * math.cos(2 * math.pi * f * i / 48000) for i, v in enumerate(w)) * 2 / 960
            amp = math.hypot(a, c); share = amp * amp * 480 / e
            if share > 0.35: hits[f].append((round(share, 2), round(amp, 2)))
print('%d keyless recordings, %d blocks of 20 ms' % (files, blocks))
for f in freqs:
    h = hits[f]
    print('%5.0f Hz: coarse test fires in %d blocks%s' % (f, len(h), (': share of energy / amplitude ' + ' '.join('%s/%s' % x for x in h[:8])) if h else ''))
