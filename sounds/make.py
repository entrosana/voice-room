"""The join and leave sounds of Voice Room, from the owner's pop (owner 2026-11-17: «use this as plop sound»,
«play it in reverse when someone leaves», «keep it high quality», then «replace it with this. same principle»
with Pop_4_789793.wav).

No resampling, no level change, no compression: the source's 44.1 kHz, 16 bit, stereo PCM as it is. Only the
silence around the pop goes, so it sounds at once in both directions:
  join  = the pop from at most 5 ms before its attack (first sample above -40 dBFS); those few quiet samples
          fade in, the attack itself is never touched. The tail ends 10 ms after the last sample above -60 dBFS
          (inaudible from there), fading out over those 10 ms; a source that ends sooner keeps its end as it is.
  leave = join backwards.
usage: python3 -I make.py [source.wav]   (default: the current source below; writes plopp-join.wav and
       plopp-leave.wav here, into site/, android res/raw (plopp_join, plopp_leave) and windows/ (join only))
history: source-Pop_or_plop_626465.wav (2026-11-17, 258 ms after the cut), then source-Pop_4_789793.wav.
"""
import math
import os
import struct
import sys
import wave

here = os.path.dirname(os.path.abspath(__file__))
src = sys.argv[1] if len(sys.argv) > 1 else os.path.join(here, 'source-Pop_4_789793.wav')
w = wave.open(src, 'rb')
ch, sw, sr, n = w.getnchannels(), w.getsampwidth(), w.getframerate(), w.getnframes()
assert (ch, sw, sr) == (2, 2, 44100), (ch, sw, sr)
s = list(struct.unpack('<%dh' % (n * ch), w.readframes(n)))
w.close()
frames = [(s[2 * i], s[2 * i + 1]) for i in range(n)]
loud = lambda f, db: abs(f[0]) > 32768 * 10 ** (db / 20) or abs(f[1]) > 32768 * 10 ** (db / 20)

attack = next(i for i, f in enumerate(frames) if loud(f, -40))
pre = min(int(0.005 * sr), attack)                 # at most 5 ms before the attack, never into it
start = attack - pre
last = max(i for i, f in enumerate(frames) if loud(f, -60))
tail = int(0.010 * sr)
end = min(n, last + 1 + tail)
join = frames[start:end]
for i in range(pre):                               # raised-cosine fade over the quiet samples before the attack
    g = 0.5 - 0.5 * math.cos(math.pi * i / pre)
    a, b = join[i]
    join[i] = (int(round(a * g)), int(round(b * g)))
if end < n:                                        # cut in the inaudible tail: fade its last 10 ms out
    for k in range(tail):
        i = len(join) - tail + k
        g = 0.5 + 0.5 * math.cos(math.pi * (k + 1) / tail)
        a, b = join[i]
        join[i] = (int(round(a * g)), int(round(b * g)))
leave = join[::-1]


def write(path, fr):
    out = wave.open(path, 'wb')
    out.setnchannels(2)
    out.setsampwidth(2)
    out.setframerate(sr)
    out.writeframes(struct.pack('<%dh' % (2 * len(fr)), *[v for f in fr for v in f]))
    out.close()


root = os.path.join(here, '..')
for name, fr in (('plopp-join.wav', join), ('plopp-leave.wav', leave)):
    write(os.path.join(here, name), fr)
    write(os.path.join(root, 'site', name), fr)
    write(os.path.join(root, 'android', 'app', 'src', 'main', 'res', 'raw', name.replace('-', '_')), fr)
write(os.path.join(root, 'windows', 'plopp-join.wav'), join)
peak = max(max(abs(a), abs(b)) for a, b in join)
print(f'{os.path.basename(src)}: attack at {attack / sr * 1000:.1f} ms, cut {start / sr * 1000:.1f}..{end / sr * 1000:.1f} ms '
      f'of {n / sr * 1000:.1f} ms = {len(join) / sr * 1000:.1f} ms; peak {20 * math.log10(peak / 32768):.2f} dBFS; '
      f'first {join[0]}, last {join[-1]}')
