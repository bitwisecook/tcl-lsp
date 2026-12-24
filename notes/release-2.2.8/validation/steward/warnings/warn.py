# warn.py FILES new old [ref]: compares W21x, W220, T100 and T101 between builds; stops if a binary gives no output
import subprocess,sys,re,collections,os
from concurrent.futures import ThreadPoolExecutor
F=open(sys.argv[1]).read().split();B=sys.argv[2:];D='/Users/jimd/src/tcl-lsp-steward/bin/tcl-'
for b in B: assert os.access(D+b,os.X_OK),b
def f(a):
    b,p=a
    try:r=subprocess.run(['nice',D+b,'diag','--dialect','tcl8.6',p],capture_output=True,text=True,timeout=60)
    except subprocess.TimeoutExpired:return b,p,None
    assert 'diagnostics=' in r.stderr,(b,p,r.returncode,r.stderr[:200])
    return b,p,{(m[1],m[2]) for m in re.finditer(r':(\d+):\d+: \w+ +(W21\d|W220|T10[01])\b',r.stdout)}
with ThreadPoolExecutor(6) as e:R=list(e.map(f,[(b,p) for p in F for b in B]))
d={(b,p):s for b,p,s in R}
for b in B:print(b,'total',sum(len(d[b,p] or ()) for p in F),'timeouts',sum(d[b,p] is None for p in F))
for n,o in zip(B,B[1:]):
    c=collections.Counter()
    for p in F:
        x,y=d[n,p],d[o,p]
        if x is None or y is None:c['timeout']+=1;continue
        for z in sorted(x-y):c['added '+z[1]]+=1;print(n,'ADDED',p.split('2.0/')[-1],z)
        for z in sorted(y-x):c['removed '+z[1]]+=1;print(n,'REMOVED',p.split('2.0/')[-1],z)
    print(n,'against',o,dict(c))
