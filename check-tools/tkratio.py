# python3 tkratio.py ROUNDS NEW OLD : Tk 8.6.18 test files, CPU seconds (least of ROUNDS), files over twice OLD's time
import subprocess,sys,os,glob
from concurrent.futures import ThreadPoolExecutor
R=int(sys.argv[1]);B=sys.argv[2:4];d='/home/user/tcl-lsp/tmp/tk8.6.18/tests'
F=sorted(f for f in glob.glob(d+'/**/*',recursive=True) if f.endswith(('.test','.tcl')))
def cpu(b,f):
    p=subprocess.Popen(['timeout','150','/home/user/bin/tcl-'+b,'diag','--enable','W210','--dialect','tcl8.6',f],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL);_,s,u=os.wait4(p.pid,0);p.returncode=s
    return float('inf') if os.WIFEXITED(s) and os.WEXITSTATUS(s)==124 else u.ru_utime+u.ru_stime
with ThreadPoolExecutor(int(os.environ.get('J','2'))) as e:T=dict(e.map(lambda f:(f,[min(cpu(b,f) for _ in range(R)) for b in B]),F))
print(len(F),'files, total',{b:round(sum(t[i] for t in T.values()),1) for i,b in enumerate(B)})
o=sorted((f for f in F if T[f][0]>2*T[f][1]),key=lambda f:-T[f][0]);print('over twice',B[1],':',len(o))
for f in o:print('  %-20s %s %.2f %s %.2f  x%.1f'%(os.path.basename(f),B[0],T[f][0],B[1],T[f][1],T[f][0]/T[f][1]))
