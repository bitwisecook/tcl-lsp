import subprocess,sys,re,collections
from concurrent.futures import ThreadPoolExecutor
F=open(sys.argv[1]).read().split();B=['227','new','3448']
def f(a):
    b,p=a
    try:o=subprocess.run(['nice','bin/tcl-'+b,'diag','--dialect','tcl8.6',p],capture_output=True,text=True,timeout=60).stdout
    except subprocess.TimeoutExpired:return b,p,None
    return b,p,{(m[1],m[2]) for m in re.finditer(r':(\d+):\d+: \w+ +(W21\d|W220|T100)\b',o)}
with ThreadPoolExecutor(6) as e:R=list(e.map(f,[(b,p) for p in F for b in B]))
d={(b,p):s for b,p,s in R};c=collections.Counter()
for p in F:
    n,o,v=d['3448',p],d['new',p],d['227',p]
    if None in(n,o,v):c['timeout']+=1;continue
    for x in n-o:c['added '+x[1]]+=1;print('ADDED',p.split('2.0/')[-1],x,'also in 227' if x in v else '')
    for x in o-n:c['removed '+x[1]]+=1
print(c)
