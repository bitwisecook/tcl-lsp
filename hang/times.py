# python3 times.py LIMIT DIALECT FOLDER BUILD... : CPU seconds of `tcl diag` per file, slowest differences first; warnings go to /tmp/r/times/BUILD
import subprocess,sys,os,glob,resource,re,time
from concurrent.futures import ThreadPoolExecutor
L=float(sys.argv[1]);D=sys.argv[2];F=sorted(glob.glob(sys.argv[3]+'/**/*.t[ec]*',recursive=True));F=[f for f in F if f.endswith(('.test','.tcl'))];B=sys.argv[4:];T={}
def run(a):
    b,f=a;d=f'/tmp/r/times/{b}';os.makedirs(d,exist_ok=True);o=open(d+'/'+f.replace('/','_')[-90:],'w')
    p=subprocess.Popen(['/home/user/bin/tcl-'+b,'diag','--enable','W210','--dialect',D,f],stdout=o,stderr=subprocess.DEVNULL);t=time.time();hz=os.sysconf('SC_CLK_TCK')
    while True:
        q,s,r=os.wait4(p.pid,os.WNOHANG)
        if q:return a,r.ru_utime+r.ru_stime
        if time.time()-t>L:p.kill();os.wait4(p.pid,0);return a,float('inf')
        time.sleep(.02)
with ThreadPoolExecutor(int(os.environ.get('J','3'))) as e:
    for a,t in e.map(run,[(b,f) for f in F for b in B]):T[a]=t
for b in B:print(b,'files',len(F),'total CPU %.0f s'%sum(t for (x,_),t in T.items() if x==b and t<1e9),'over the limit',[os.path.basename(f) for f in F if T[b,f]>1e9])
if len(B)>1:
    r=sorted(F,key=lambda f:-(min(T[B[0],f],1e6)-min(T[B[1],f],1e6)))
    for f in r[:15]:print('  %-24s'%os.path.basename(f),' '.join('%s %.1f'%(b,T[b,f]) for b in B))
