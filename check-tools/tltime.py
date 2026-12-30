# python3 tltime.py ROUNDS BUILD... : CPU seconds of `tcl diag` over each Tcllib list, builds taking turns file by file
import subprocess,sys,os,resource,collections,threading
from concurrent.futures import ThreadPoolExecutor
N=int(sys.argv[1]);B=sys.argv[2:]
def cpu(a):
    p=subprocess.Popen(a,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL);_,s,u=os.wait4(p.pid,0);p.returncode=s;assert s==0 or os.WIFEXITED(s),a;return u.ru_utime+u.ru_stime
for name,l in(('src','/tmp/steward/run/files-src'),('wide','/tmp/steward/run/files-wide')):
    F=[f for f in open(l).read().split() if 'fumagic/filetypes.tcl' not in f]
    def one(f):return f,{b:min(cpu(['/home/user/bin/tcl-'+b,'diag','--dialect','tcl8.6',f]) for _ in range(N)) for b in B}
    with ThreadPoolExecutor(int(os.environ.get('J','2'))) as e:r=dict(e.map(one,F))
    t={b:sum(v[b] for v in r.values()) for b in B};print(name,len(F),'files',{b:round(x,1) for b,x in t.items()},'against',B[-1],{b:f'{100*x/t[B[-1]]-100:+.1f}%' for b,x in t.items()})
    for f,v in sorted(r.items(),key=lambda q:q[1][B[-1]]-q[1][B[0]])[:6]:print('  ',f.split('/modules/')[-1],{b:round(x,2) for b,x in v.items()})
