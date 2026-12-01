#!/usr/bin/env python3
"""Writes a recording of someone whistling, made by formula, for the whistle tests (whistlerun.sh).

    python3 -I make-whistle.py out.wav          48 kHz, mono, 16 bit, 10 s, to be played in a loop

Three whistles with a quiet room between them, as a mouth makes them: nearly one tone, a little unsteady
(a slow waver, a faint second harmonic, the breath's hiss 34 dB below the tone), each fading in and out.

    1.0 to 2.5 s    1800 Hz, steady
    4.0 to 5.0 s    2000 rising to 2600 Hz
    6.5 to 8.5 s    1200 Hz, softer

Real recordings are better (e14 has forty); this one is what a cloud session can make, and it is the same
every time (the noise comes from a fixed seed).
"""
import math, random, struct, sys, wave

RATE = 48000
WHISTLES = [  # start, end (s), Hz at start, Hz at end, peak (1 = full scale)
    (1.0, 2.5, 1800.0, 1800.0, 0.25),
    (4.0, 5.0, 2000.0, 2600.0, 0.25),
    (6.5, 8.5, 1200.0, 1200.0, 0.10),
]
SECONDS = 10.0


def main(path):
    rnd = random.Random(20261123)
    n = int(SECONDS * RATE)
    out = [0.0] * n
    hiss = 0.0
    for i in range(n):   # the room: a soft hiss, about -62 dB
        hiss = 0.6 * hiss + 0.4 * rnd.uniform(-1, 1)
        out[i] = 0.0016 * hiss
    for (t0, t1, f0, f1, peak) in WHISTLES:
        phase = 0.0
        breath = 0.0
        a, b = int(t0 * RATE), int(t1 * RATE)
        for i in range(a, b):
            t = (i - a) / RATE
            along = (i - a) / (b - a)
            hz = f0 + (f1 - f0) * along + 12.0 * math.sin(2 * math.pi * 5.0 * t)   # a slow waver
            phase += 2 * math.pi * hz / RATE
            fade = min(1.0, t / 0.04, (t1 - t0 - t) / 0.06)   # 40 ms in, 60 ms out
            breath = 0.5 * breath + 0.5 * rnd.uniform(-1, 1)
            out[i] += peak * fade * (math.sin(phase) + 0.02 * math.sin(2 * phase) + 0.02 * breath)
    with wave.open(path, 'wb') as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(b''.join(struct.pack('<h', max(-32767, min(32767, int(round(s * 32767))))) for s in out))


if __name__ == '__main__':
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
