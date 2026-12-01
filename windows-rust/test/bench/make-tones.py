#!/usr/bin/env python3
"""The bench's test tones: tone_440.wav, tone_1000.wav, tone_1700.wav (10 s, 48 kHz, mono, 16 bit), written
next to this file. Browser peers play them as their fake microphone (--use-file-for-fake-audio-capture)."""
import math, os, struct, sys, wave

AMP = float(sys.argv[1]) if len(sys.argv) > 1 else 0.275   # what the original files had (peak 9000)
HERE = os.path.dirname(os.path.abspath(__file__))
for hz in (440, 1000, 1700):
    w = wave.open(os.path.join(HERE, f'tone_{hz}.wav'), 'wb')
    w.setnchannels(1); w.setsampwidth(2); w.setframerate(48000)
    w.writeframes(b''.join(struct.pack('<h', int(AMP * 32767 * math.sin(2 * math.pi * hz * i / 48000))) for i in range(480000)))
    w.close()
print('written: tone_440.wav, tone_1000.wav, tone_1700.wav')
