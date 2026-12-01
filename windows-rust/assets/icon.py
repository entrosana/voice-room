#!/usr/bin/env python3
"""The app icon: the same as the current Windows app's, the round Voice Room icon (assets/voice-room-round-<size>.png
at the repository's top, drawn from assets/voice-room-round.svg; windows/winres/winres.json uses the same files).
The owner, 2026-11-23: first «also change the icon» (its outer ring in the logo's rust, beside the amber dot that
marked this app until 0.5.3), then «change rust icon also to the same as web». So no mark on the icon any more:
inside the window the logo's rust ring and "native rust build" tell the two apps apart.
Writes assets/icons/app-<size>.png (the window's icon, src/app/main.rs) and res/voiceroom-native.ico (the EXE's
and the notification area's, build.rs). prepare.py runs this too.
   python3 -I assets/icon.py        (needs Pillow and ImageMagick's convert)"""
import os
import subprocess

from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, '..', '..'))
SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)


def build():
    pngs = []
    for s in SIZES:
        im = Image.open(os.path.join(REPO, 'assets', f'voice-room-round-{s}.png')).convert('RGBA')
        p = os.path.join(HERE, 'icons', f'app-{s}.png')
        im.save(p)
        pngs.append(p)
    subprocess.run(['convert', *pngs, os.path.join(HERE, '..', 'res', 'voiceroom-native.ico')], check=True)
    print('icon written: app-*.png, res/voiceroom-native.ico (the web app\'s round icon)')


if __name__ == '__main__':
    build()
