#!/usr/bin/env python3
"""Lays the page's own ring beside the app's (test/ownring.sh): per microphone level, how high each ring
stood on average and at its 90th percentile, from the eighth second on (a gain control needs a moment).

    python3 -I ownringcmp.py test/out/ownring 0 15 30
"""
import sys


def levels(path, name=None):
    rows = []
    for line in open(path, encoding='utf-8', errors='replace'):
        f = line.rstrip('\n').split('\t')
        try:
            if name is None:
                rows.append((float(f[0]), float(f[1])))
            elif f[1] == name:
                rows.append((float(f[0]), float(f[2])))
        except (ValueError, IndexError):
            pass
    if not rows:
        return None
    t0 = rows[0][0]
    late = sorted(v for t, v in rows if t - t0 >= 8000)
    if not late:
        return None
    return sum(late) / len(late), late[int(0.9 * (len(late) - 1))], len(late)


def main(out, downs):
    print('microphone        the page: mean, 90th    the app: mean, 90th    app - page (mean)')
    worst = 0.0
    for q in downs:
        web = levels('%s/q%s/web-own.tsv' % (out, q))
        app = levels('%s/q%s/native-own.tsv' % (out, q), 'Native')
        if not web or not app:
            print('%3s dB quieter    no data (page: %s, app: %s)' % (q, web, app))
            worst = 9.0
            continue
        diff = app[0] - web[0]
        worst = max(worst, abs(diff))
        print('%3s dB quieter      %.3f   %.3f           %.3f   %.3f          %+.3f' % (q, web[0], web[1], app[0], app[1], diff))
    print('largest difference of the mean: %.3f (a bar is 0 to 1)' % worst)
    return 0 if worst <= 0.05 else 1


if __name__ == '__main__':
    sys.exit(main(sys.argv[1], sys.argv[2:] or ['0', '15', '30']))
