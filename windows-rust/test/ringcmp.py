# The talker's ring bar by bar, web app against native app (test/reactrun.sh's web.tsv and native.tsv): for each
# of the 20 bars its mean level in both, the difference, and how well the two move together over time.
#   python3 ringcmp.py <folder>
import sys, statistics as st
D = sys.argv[1]
web = {}
for line in open(D + '/web.tsv'):
    f = line.rstrip('\n').split('\t')
    if len(f) >= 23: web.setdefault(f[1], []).append((int(f[0]), [float(x) for x in f[3:23]]))
wid = max(web, key=lambda i: sum(sum(b) for _, b in web[i]) / len(web[i]))
W = web[wid]
N = [(int(f[0]), [float(x) for x in f[4:24]]) for f in (l.rstrip('\n').split('\t') for l in open(D + '/native.tsv')) if f[1] == 'Web Talk' and len(f) >= 24]
t0 = max(W[0][0], N[0][0]) + 2000; t1 = min(W[-1][0], N[-1][0])
W = [x for x in W if t0 <= x[0] <= t1]; N = [x for x in N if t0 <= x[0] <= t1]
def grid(S, k):
    out = []; j = 0
    for t in range(t0, t1, 10):
        while j + 1 < len(S) and S[j + 1][0] <= t: j += 1
        out.append(S[j][1][k])
    return out
def corr(a, b):
    ma, mb = st.mean(a), st.mean(b); sa, sb = st.pstdev(a), st.pstdev(b)
    return sum((x - ma) * (y - mb) for x, y in zip(a, b)) / (len(a) * sa * sb) if sa and sb else float('nan')
print(f'{len(W)} looks of the page, {len(N)} of the app, over {(t1 - t0) / 1000:.1f} s')
print('bar   page mean   app mean   app - page   page sd   app sd   in step')
worst = 0.0
for k in range(20):
    w = [b[k] for _, b in W]; n = [b[k] for _, b in N]
    d = st.mean(n) - st.mean(w); worst = max(worst, abs(d))
    print(f'{k:3d}   {st.mean(w):9.3f}  {st.mean(n):9.3f}   {d:+10.3f}   {st.pstdev(w):7.3f}  {st.pstdev(n):7.3f}   {corr(grid(W, k), grid(N, k)):7.3f}')
print(f'largest difference of a bar\'s mean: {worst:.3f} (a bar is 0 to 1)')
