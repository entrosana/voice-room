# 60 s of voice-like sound for the test peer (Chromium's own fake mic only beeps,
# too short for LiveKit to count as speaking): 170 Hz harmonic buzz, syllables
# at ~4 Hz, 2.5 s talking / 1.5 s pause, peak about -10 dBFS. Mono 48 kHz 16-bit.
import math, struct, sys, wave
sr = 48000; out = bytearray()
for i in range(sr * 60):
    t = i / sr
    syl = 0.55 + 0.45 * math.sin(2 * math.pi * 4.2 * t) ** 2
    f0 = 170 + 25 * math.sin(2 * math.pi * 0.7 * t)
    v = sum(math.sin(2 * math.pi * f0 * k * t) / k for k in range(1, 12))
    a = 0.3 * syl if (t % 4.0) < 2.5 else 0.0
    out += struct.pack("<h", int(max(-1, min(1, a * v * 0.6)) * 32767))
w = wave.open(sys.argv[1], "wb"); w.setnchannels(1); w.setsampwidth(2); w.setframerate(sr); w.writeframes(bytes(out)); w.close()
