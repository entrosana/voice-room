# Compares the talker's ring over time: web app (web.tsv, the analyser with the most movement) against the
# native app (native.tsv, the row named "Web Talk"). Both on one time line, from the moment both have data.
import sys, statistics as st
D = sys.argv[1]
web = {}
for line in open(D + '/web.tsv'):
    t, i, a = line.split('\t')[:3]; web.setdefault(i, []).append((int(t), float(a)))
wid = max(web, key=lambda i: sum(a for _, a in web[i]) / len(web[i]))
W = web[wid]
# native.tsv: unix ms, name, average level, and since 0.4.1 the number of the look (not used here)
N = [(int(f[0]), float(f[2])) for f in (l.rstrip('\n').split('\t') for l in open(D + '/native.tsv')) if f[1] == 'Web Talk']
t0 = max(W[0][0], N[0][0]) + 2000; t1 = min(W[-1][0], N[-1][0])
W = [x for x in W if t0 <= x[0] <= t1]; N = [x for x in N if t0 <= x[0] <= t1]
def stats(name, S):
    ts = [t for t, _ in S]; av = [a for _, a in S]
    gaps = [b - a for a, b in zip(ts, ts[1:])]
    steps = [abs(b - a) for a, b in zip(av, av[1:])]
    print(f'{name:7s} updates {len(S):4d}  interval ms median {st.median(gaps):5.1f} p90 {sorted(gaps)[int(len(gaps)*0.9)]:5.1f}  '
          f'level mean {st.mean(av):.3f} sd {st.pstdev(av):.3f} max {max(av):.3f}  change per update mean {st.mean(steps):.4f}  per second {sum(steps)/((ts[-1]-ts[0])/1000):.3f}')
stats('web', W); stats('native', N)
# the two on a 10 ms grid (the last value holds), cross-correlated
def grid(S):
    out = []; j = 0
    for t in range(t0, t1, 10):
        while j + 1 < len(S) and S[j + 1][0] <= t: j += 1
        out.append(S[j][1])
    return out
gw, gn = grid(W), grid(N)
def corr(a, b):
    ma, mb = st.mean(a), st.mean(b); sa, sb = st.pstdev(a), st.pstdev(b)
    return sum((x - ma) * (y - mb) for x, y in zip(a, b)) / (len(a) * sa * sb) if sa and sb else 0
best = max(((corr(gw[max(0,-k):len(gw)-max(0,k)], gn[max(0,k):len(gn)-max(0,-k)]), k * 10) for k in range(-30, 31)))
print(f'same movement: correlation {best[0]:.3f} with the native app {best[1]:+d} ms behind the web app')
