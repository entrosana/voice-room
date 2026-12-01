# Is there a clean stretch of a given tone in a recording? (48 kHz mono s16le)
# Slides a 10 ms window in 2.5 ms steps; a window counts as "clean tone at f" when a sine of frequency f
# explains more than 90 % of its energy AND its amplitude is close to what the talker sends (0.3 of full scale).
# Decoded ciphertext is noise: it can put some energy near any frequency, but it does not make clean sines at
# the talker's exact frequency and level. An unencrypted 20 ms frame would give about 5 such windows in a row.
import math, struct, sys
def scan(path, freqs, win=480, hop=120):
    raw = open(path, 'rb').read()
    x = [v / 32768.0 for v in struct.unpack('<%dh' % (len(raw) // 2), raw[:len(raw) // 2 * 2])]
    tabs = {f: ([math.sin(2 * math.pi * f * i / 48000) for i in range(win)], [math.cos(2 * math.pi * f * i / 48000) for i in range(win)]) for f in freqs}
    out = {f: [] for f in freqs}
    for start in range(0, len(x) - win, hop):
        w = x[start:start + win]
        e = sum(v * v for v in w)
        if e / win < 1e-6:      # quieter than -60 dBFS: nothing there
            continue
        for f in freqs:
            s, c = tabs[f]
            a = sum(v * t for v, t in zip(w, s)) * 2 / win
            b = sum(v * t for v, t in zip(w, c)) * 2 / win
            amp = math.hypot(a, b)
            share = (amp * amp * win / 2) / e
            if share > 0.9 and 0.2 <= amp <= 0.4:
                out[f].append(round(start / 48.0))   # ms from the start of the recording
    return len(x) / 48000.0, out
if __name__ == '__main__':
    freqs = [float(f) for f in sys.argv[2].split(',')]
    secs, out = scan(sys.argv[1], freqs)
    print('%.1f s' % secs, ' '.join('%g Hz: %d clean windows%s' % (f, len(v), (' at ms ' + ','.join(map(str, v[:6]))) if v else '') for f, v in out.items()))
