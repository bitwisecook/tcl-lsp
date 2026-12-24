"""corp.py OLD NEW STRIDE : compare opt output and diagnostic codes on real Tcl files"""
import subprocess,sys,glob,concurrent.futures as cf,collections,re,pathlib
import os
R=os.environ.get('TCL_LSP_ROOT','.')
fs=[f for p in ('samples/**/*.tcl','samples/**/*.irul*','tests/**/*.tcl','rust/**/tests/**/*.tcl') for f in glob.glob(R+'/'+p,recursive=True)]
fs+=glob.glob(R+'/tmp/tcllib-2.0/modules/**/*.tcl',recursive=True)+glob.glob(R+'/tmp/t*/library/**/*.tcl',recursive=True)
fs=sorted({f for f in fs if pathlib.Path(f).stat().st_size<60000 and '/target/' not in f and '/.deps/' not in f})[int(sys.argv[4]) if len(sys.argv)>4 else 0::int(sys.argv[3])]
def run(f):
    r=[]
    for b in sys.argv[1:3]:
        try:
            o=subprocess.run([b,'opt','--profile','full',f],capture_output=True,text=True,timeout=60,errors='replace').stdout
            d=subprocess.run([b,'diag','--json',f],capture_output=True,text=True,timeout=60,errors='replace').stdout
            r.append((o,re.findall(r'"code": ?"(\w+)"',d)))
        except subprocess.TimeoutExpired: r.append(('TO',[]))
    return f,r
dif=0;dc=collections.Counter();oc=collections.Counter();tot=0
with cf.ThreadPoolExecutor(4) as ex:
    for f,(a,b) in ex.map(run,fs):
        c=collections.Counter(b[1]);c.subtract(a[1]);c={k:v for k,v in c.items() if v}
        oa,ob=(re.findall(r'^# (O\d+)',x[0],re.M) for x in (a,b));tot+=len(oa)
        e=collections.Counter(ob);e.subtract(oa);e={k:v for k,v in e.items() if v}
        for k,v in c.items():dc[k]+=v
        for k,v in e.items():oc[k]+=v
        if a[0]!=b[0] or c:dif+=1;print(f.replace(R,''),e,c)
print(len(fs),'files',dif,'differ; rewrites before',tot,'change',dict(oc),'diagnostics',dict(dc))
