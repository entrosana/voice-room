#!/usr/bin/env python3
"""The ring for calls (CALLS.md), one file for all apps: sounds/ring.wav.

SUPERSEDED 2026-11-24: ring.wav is now Chopin's Waltz Op. 64 No. 2 on the join pop, made by
~/sygnif/media/audio/ring-classical/render.py (pops() → Chopin_64-2_pop_as_written; CALLS.md). Running this script
would overwrite it with the old marimba below.

44.1 kHz, 16-bit, mono, one 2.4 s phrase that the apps loop while a call rings (30 s at most): a soft
marimba-like arpeggio, A5 C#6 E6, then A5 C#6 E6 A6. Each note is a sine with a quieter 4th partial (a
marimba bar's strongest overtone), a 3 ms attack and an exponential decay; peak -3 dBFS; the phrase ends
in silence, so the loop has no click. Made, not recorded: replace ring.wav with any sound in the same
format and the apps loop that instead.

    python3 -I sounds/make_ring.py            writes sounds/ring.wav next to this file
"""
import os
import wave

import numpy as np

SR = 44100
LENGTH = 2.4
PHRASE = [(0.00, 880.00), (0.14, 1108.73), (0.28, 1318.51),
          (0.70, 880.00), (0.84, 1108.73), (0.98, 1318.51), (1.12, 1760.00)]


def note(f, dur=0.9):
    t = np.arange(int(SR * dur)) / SR
    body = np.minimum(t / 0.003, 1.0) * np.exp(-t / 0.16)
    shimmer = np.minimum(t / 0.002, 1.0) * np.exp(-t / 0.05)
    return np.sin(2 * np.pi * f * t) * body + 0.18 * np.sin(2 * np.pi * 4 * f * t) * shimmer


def main():
    out = np.zeros(int(SR * LENGTH))
    for start, f in PHRASE:
        n = note(f)
        i = int(SR * start)
        k = min(len(n), len(out) - i)
        out[i:i + k] += n[:k]
    out *= 10 ** (-3 / 20) / np.max(np.abs(out))
    tail = int(SR * 0.05)   # whatever is left of the last decay fades to zero before the loop starts again
    out[-tail:] *= np.linspace(1.0, 0.0, tail)
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'ring.wav')
    with wave.open(path, 'wb') as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(np.round(out * 32767).astype('<i2').tobytes())
    print(f'{path}: {LENGTH} s, {os.path.getsize(path)} bytes, peak {20 * np.log10(np.max(np.abs(out))):.1f} dBFS')


if __name__ == '__main__':
    main()
