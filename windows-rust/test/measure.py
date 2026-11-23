# How bright is the light between the bars? For each ring: find the avatar's disc, then walk circles around it
# and estimate how much cyan lies over the row's ground: the low values are the haze between bars, the high ones the bars.
import sys, math
from PIL import Image
import os
S = (os.environ.get('OUT') or os.path.join(os.path.dirname(os.path.abspath(__file__)), 'out')) + '/'   # the pictures' folder
def centers(im, x0, x1):
    w,h=im.size; px=im.load(); rows={}
    for y in range(h):
        for x in range(x0,x1):
            r,g,b=px[x,y]
            if abs(r-36)<=7 and abs(g-64)<=8 and abs(b-76)<=9: rows.setdefault(y,[]).append(x)
    ys=sorted(y for y,v in rows.items() if len(v)>40)
    groups=[]; 
    for y in ys:
        if groups and y-groups[-1][-1]<=2: groups[-1].append(y)
        else: groups.append([y])
    out=[]
    for g in groups:
        if len(g)<50: continue
        xs=[x for y in g for x in rows[y]]
        out.append((sum(xs)/len(xs), (g[0]+g[-1])/2))
    return out
def ringstats(im, c, scale=2):
    px=im.load(); res={}
    for rpt in (26.5,28,30,32):
        vals=[]
        for i in range(720):
            a=i/720*2*math.pi; x=c[0]+math.cos(a)*rpt*scale; y=c[1]+math.sin(a)*rpt*scale
            if not (0<=x<im.size[0] and 0<=y<im.size[1]): continue
            g=px[int(x),int(y)][1]; vals.append(max(0,(g-35)/(212-35)))
        vals.sort(); n=len(vals)
        res[rpt]=(round(vals[int(n*0.1)],2), round(vals[int(n*0.5)],2), round(vals[int(n*0.9)],2))
    return res
for name in sys.argv[1:]:
    im=Image.open(S+name).convert('RGB')
    for c in centers(im, 60, 240):
        print(name, 'ring at', tuple(round(v) for v in c), {k: v for k, v in ringstats(im, c).items()})
