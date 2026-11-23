#!/usr/bin/env python3
"""Offers the native Windows app on the room page as a second Windows link, beside the current one.

    python3 -I native-download.py path/to/site        (changes index.php, .htaccess and style.css there
                                                        in place; a second run changes nothing)

Run it on the site's files that are live (on e14: ~/voice-metanet/site), not on the site/ of the branch this
script is on: that copy is older than what is live, and deploying it would take the page back.

The owner's choice (2026-11-23), asked how the page should offer the native app: «as a second windows link
beside it». What this puts into a copy of the site:

- index.php, the "Get the app" line: after "Windows" a second link, "Windows native <version>", to
  download/VoiceRoomNative.exe. It is only there while download/windows-native.json names a version. So the
  page can carry this long before there is an EXE: the link appears by itself when ../publish.sh has put the
  EXE and that file up, and goes again when the file is taken away.
- .htaccess: those two files may be fetched (every address the site does not name answers 404), and they
  are always asked for again, never handed out from a cache, as the other two apps and their version files.
- style.css: a link in that line is never broken in two. With three links the line takes two rows (in a
  phone's width and in the app's window alike); it now breaks between the links, not inside "Windows native".

The two Windows apps live side by side: their EXEs, their folders under %LOCALAPPDATA% (VoiceRoom,
VoiceRoomNative), their icons in the notification area and their "Start with Windows" entries have names of
their own.

It is kept as a script on purpose, like owner-app-data.py: site/ is shared with other work and is what gets
deployed, so the change goes into site/ only when the owner has said to deploy it (README.md here).
"""
import io, os, sys

MARK = 'windows-native.json'
LABEL = 'Windows native'   # the link's words on the page; the version follows by itself


def swap(s, old, new, what):
    assert s.count(old) == 1, 'not found exactly once (%s): %s' % (what, old[:80])
    return s.replace(old, new)


def page(path):
    s = io.open(path, encoding='utf-8').read()
    if MARK in s:
        print('already there:', path)
        return
    s = swap(
        s,
        "(download/version.json: Android, download/windows.json: Windows). The ?v= in\n",
        "(download/version.json: Android, download/windows.json: Windows,\n"
        "// download/windows-native.json: the native Windows app, offered only while that\n"
        "// file is there). The ?v= in\n",
        'the comment over $appVersion',
    )
    s = swap(
        s,
        "<?= $dl('VoiceRoom.exe', 'Windows', $appVersion('windows.json', 'version')) ?></p>",
        "<?= $dl('VoiceRoom.exe', 'Windows', $appVersion('windows.json', 'version')) ?>"
        "<?php $native = $appVersion('windows-native.json', 'version'); if ($native !== ''): ?>"
        "&nbsp;· <?= $dl('VoiceRoomNative.exe', '" + LABEL + "', $native) ?><?php endif; ?></p>",
        'the "Get the app" line',
    )
    io.open(path, 'w', encoding='utf-8', newline='').write(s)
    print('changed:', path)


def rules(path):
    s = io.open(path, encoding='utf-8').read()
    if MARK.replace('.', r'\.') in s:
        print('already there:', path)
        return
    s = swap(   # never an old copy from a cache, as for the other two apps and their files
        s,
        r'<FilesMatch "^(VoiceRoom\.(apk|exe)|version\.json|windows\.json)$">',
        r'<FilesMatch "^(VoiceRoom\.(apk|exe)|VoiceRoomNative\.exe|version\.json|windows\.json|windows-native\.json)$">',
        'the no-cache rule for the apps',
    )
    s = swap(
        s,
        r"RewriteRule ^download/(VoiceRoom\.(apk|exe)|version\.json|windows\.json)$ - [L]",
        r"RewriteRule ^download/(VoiceRoom\.(apk|exe)|VoiceRoomNative\.exe|version\.json|windows\.json|windows-native\.json)$ - [L]",
        'the rule for download/',
    )
    io.open(path, 'w', encoding='utf-8', newline='').write(s)
    print('changed:', path)


def looks(path):
    s = io.open(path, encoding='utf-8').read()
    old = ".getapp a { color: var(--ink-2); text-decoration: underline; text-underline-offset: 3px; }"
    new = ".getapp a { color: var(--ink-2); text-decoration: underline; text-underline-offset: 3px; white-space: nowrap; }"
    if new in s:
        print('already there:', path)
        return
    s = swap(s, old, new, 'the links of the "Get the app" line')
    io.open(path, 'w', encoding='utf-8', newline='').write(s)
    print('changed:', path)


if __name__ == '__main__':
    if len(sys.argv) != 2 or not os.path.isdir(sys.argv[1]):
        sys.exit(__doc__)
    missing = 0
    for name, change in (('index.php', page), ('.htaccess', rules), ('style.css', looks)):
        path = os.path.join(sys.argv[1], name)
        if os.path.isfile(path):
            change(path)
        else:   # the bench's copy of the site has no .htaccess (php -S serves it); the real site has both
            print('not there, nothing done:', path)
            missing += 1
    sys.exit(1 if missing else 0)
