# Lays the web app's rings and the native ones on top of each other: per ring, how much cyan lies at each
# distance from the centre (mean over the whole circle), and the mean difference of the two pictures.
import sys, math
from PIL import Image, ImageChops
import os
S = (os.environ.get('OUT') or os.path.join(os.path.dirname(os.path.abspath(__file__)), 'out')) + '/'   # the pictures' folder
def cyan(px, x, y): return max(0.0, (px[x, y][1] - 35) / (212 - 35))
for sc in (1, 2):
    w = Image.open(S + f'calib-web-{sc}x.png').convert('RGB'); n = Image.open(S + f'calib-native-{sc}x.png').convert('RGB')
    if w.size != n.size: print('sizes differ', w.size, n.size); continue
    pw, pn = w.load(), n.load()
    print(f'--- {sc}x  (cyan at radius 26.5 / 28 / 30 / 32 / 34 pt: web | native)')
    for i, name in enumerate(['voice slope', 'all half', 'near silent', 'all full', 'one peak']):
        cx, cy = (8 + i * 80 + 32) * sc, (8 + 32) * sc
        row = []
        for r in (26.5, 28, 30, 32, 34):
            a = b = 0.0; m = 720
            for k in range(m):
                t = k / m * 2 * math.pi; x = int(cx + math.cos(t) * r * sc); y = int(cy + math.sin(t) * r * sc)
                if 0 <= x < w.size[0] and 0 <= y < w.size[1]: a += cyan(pw, x, y); b += cyan(pn, x, y)
            row.append(f'{a/m:.2f}|{b/m:.2f}')
        box = (cx - 32 * sc, cy - 32 * sc, cx + 32 * sc, cy + 32 * sc)
        d = ImageChops.difference(w.crop(box), n.crop(box)).convert('L'); h = d.histogram()
        mean = sum(v * c for v, c in enumerate(h)) / sum(h)
        print(f'{name:12s} ' + '  '.join(row) + f'   mean difference {mean:.1f} of 255')
