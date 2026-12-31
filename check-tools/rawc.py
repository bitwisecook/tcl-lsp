# rawc.py OUTDIR new old...: every output line of `tcl diag` with column, severity and whole text, counted; FILES lists the input
import subprocess,sys,re,collections,json,os
from concurrent.futures import ThreadPoolExecutor
O,B=sys.argv[1],sys.argv[2:];F=open(os.environ['FILES']).read().split();S=os.environ.get('SUF','')
def f(a):
    b,p=a;r=subprocess.run(['/home/user/bin/tcl-'+b,'diag','--enable','W123','--dialect','tcl8.6',p],capture_output=True,text=True,errors='replace',timeout=1500)
    m=re.search(r'diagnostics=(\d+)',r.stderr);assert m,(b,p,r.stderr[:200])
    l=r.stdout.splitlines();n=sum(x.startswith(p+':') for x in l);assert n==int(m[1]),(b,p,n,m[1])
    return p,l
d={}
for b in B:
    c=f'{O}/raw-{b}{S}.json'
    if not os.path.exists(c):
        with ThreadPoolExecutor(3) as e:json.dump(dict(e.map(f,[(b,p) for p in sorted(F,key=os.path.getsize,reverse=True)])),open(c+'.t','w'));os.rename(c+'.t',c)
    d[b]=json.load(open(c));assert len(d[b])==len(F)
    print('==',b,len(F),'files',sum(any(x.startswith(p+':') for x in v) for p,v in d[b].items()),'with warnings',sum(x.startswith(p+':') for p,v in d[b].items() for x in v),'warnings',flush=True)
for o in B[1:]:
    n=0
    for p in F:
        x,y=map(collections.Counter,(d[B[0]][p],d[o][p]))
        for s,z in (('ADDED',x-y),('REMOVED',y-x)):
            for q in sorted(z.elements()):n+=1;print(B[0],'vs',o,s,re.split('tcllib-(?:src|wide)/',q)[-1])
    print('==',B[0],'against',o,n,'lines differ',flush=True)
