# allw.py new old...: every diagnostic code on Tcllib, new against each old build; no file is dropped for time
import subprocess,sys,re,collections,time
from concurrent.futures import ThreadPoolExecutor
F=[f for f in open('/tmp/steward/run/files-src').read().split()];B=sys.argv[1:]
def f(a):
    b,p=a;r=subprocess.run(['/tmp/steward/bin/tcl-'+b,'diag','--enable','W123','--dialect','tcl8.6']+p,capture_output=True,text=True,timeout=1500);assert 'diagnostics=' in r.stderr,(b,p,r.stderr[:200])
    o={q:set() for q in p}
    for m in re.finditer(r'(?m)^(/\S+?):(\d+):(\d+): \w+ +([A-Z]+\d+) +(.*)$',r.stdout):o[m[1]].add((m[2],m[4],m[5][:110]))
    return b,o
d={b:{} for b in B}
with ThreadPoolExecutor(4) as e:
    for b,o in e.map(f,[(b,[p]) for b in B for p in F]):d[b].update(o)
for o in B[1:]:
    c=collections.Counter()
    for p in F:
        x,y=d[B[0]][p],d[o][p]
        for s,z in (('ADDED',x-y),('REMOVED',y-x)):
            for q in sorted(z):c[s,q[1]]+=1;print(B[0],'vs',o,s,p.split('tcllib-src/')[-1],*q)
    print('==',B[0],'against',o,dict(c),'totals',sum(map(len,d[B[0]].values())),sum(map(len,d[o].values())),len(F),'files')
