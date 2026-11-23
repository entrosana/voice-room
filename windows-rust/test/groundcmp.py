# Lays the native app's bare ground (ground.sh) beside the browser's (ground.js), pixel by pixel.
# Passes when, in each of the four pictures, the mean difference is under 1 of 255 and no more than 2.5 % of
# the pixels are off by more than 3: the grain is then the page's own pattern, not just as strong. (The
# page's style rule worked out with exact arithmetic is about 0.7 away from what Chromium paints; the app
# cannot be closer than that.)
#   python3 groundcmp.py <folder>      exit 1 otherwise
import sys
import numpy as np
from PIL import Image
D = sys.argv[1]
bad = 0
for look in ('dark', 'light'):
    for sc in (1, 2):
        try:
            a = np.asarray(Image.open(f'{D}/web-{look}-{sc}x.png').convert('RGB')).astype(float)
            b = np.asarray(Image.open(f'{D}/native-{look}-{sc}x.png').convert('RGB')).astype(float)
        except FileNotFoundError as e:
            print(f'{look} {sc}x: {e.filename} is missing'); bad += 1; continue
        h, w = min(a.shape[0], b.shape[0]), min(a.shape[1], b.shape[1])
        d = np.abs(a[:h, :w] - b[:h, :w])
        mean, far = d.mean(), 100 * (d.max(axis=2) > 3).mean()
        level = (a[:h, :w].mean(axis=(0, 1)) - b[:h, :w].mean(axis=(0, 1)))
        ok = mean < 1.0 and far <= 2.5 and (a.shape == b.shape)
        bad += not ok
        print(f'{"ok  " if ok else "OFF "} {look} {sc}x ({w} x {h}): mean difference {mean:.2f} of 255, largest {d.max():.0f}, '
              f'{far:.2f} % of pixels off by more than 3; brightness page minus window {level.round(2)}')
print('the ground is the page\'s' if not bad else f'{bad} picture(s) off')
sys.exit(1 if bad else 0)
