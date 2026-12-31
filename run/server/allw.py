# allw.py new old: every diagnostic code on Tcllib, new against old
import subprocess,sys,re,collections
from concurrent.futures import ThreadPoolExecutor
F=open('/home/jimd/src/tcl-lsp-steward/run/files-src').read().split();B=sys.argv[1:3]
def f(a):
    b,p=a
    try:r=subprocess.run(["nice","/home/jimd/src/tcl-lsp-steward/bin/tcl-"+b,"diag","--enable","W123",'--dialect','tcl8.6',p],capture_output=True,text=True,timeout=60)
    except subprocess.TimeoutExpired:return b,p,None
    if r.returncode not in(0,1) or "diagnostics=" not in r.stdout+r.stderr:sys.exit(f"no result: {b} {p} {r.returncode} {r.stderr[:200]}")
    return b,p,{(m[1],m[3],m[4][:110]) for m in re.finditer(r':(\d+):(\d+): \w+ +([A-Z]+\d+) +(.*)',r.stdout)}
with ThreadPoolExecutor(8) as e:d={(b,p):s for b,p,s in e.map(f,[(b,p) for p in F for b in B])}
c=collections.Counter()
for p in F:
    x,y=d[B[0],p],d[B[1],p]
    if x is None or y is None:print('timeout',p);continue
    for s,z in (('ADDED',x-y),('REMOVED',y-x)):
        for q in sorted(z):c[s,q[1]]+=1;print(s,p.split('tcllib-src/')[-1],*q)
print(dict(c),sum(len(v or ()) for (b,p),v in d.items() if b==B[0]))
n=[sum(len(v or ()) for (b,p),v in d.items() if b==x) for x in B];print("files",len(F),"warnings",dict(zip(B,n)))
if not all(n):sys.exit("NOTHING READ")
