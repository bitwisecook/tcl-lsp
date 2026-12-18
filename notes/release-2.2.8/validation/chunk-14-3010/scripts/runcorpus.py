#!/usr/bin/env python3
import subprocess,json,time,glob,os
HERE=os.path.dirname(os.path.abspath(__file__)); C=os.path.join(HERE,'..','corpus'); R=os.path.join(HERE,'..','results')
BIN={'fixed':'/home/user/rc/target/debug/tcl','base':'/home/user/rc4/target/debug/tcl'}
files=sorted(glob.glob(C+'/*.irul')+glob.glob(C+'/*.irule')+glob.glob(C+'/*.irules'))
out={}
for b,t in BIN.items():
    t0=time.time()
    p=subprocess.run(['bash','-c','TIMEFORMAT=%U+%S; time "$@"','x',t,'diag','--json','--dialect','f5-irules']+files,capture_output=True,text=True,timeout=3000)
    out[b]=dict(rc=p.returncode,out=p.stdout,err=p.stderr[-300:],wall=round(time.time()-t0,1))
    print(b,p.returncode,out[b]['wall'],p.stderr.strip().splitlines()[-1:],flush=True)
json.dump(out,open(os.path.join(R,'corpus-diag.json'),'w'))
# per-file opt + callgraph for the 50-sample subset (27 tracked + 23 probe rules)
sample=sorted(glob.glob(C+'/T*'))+sorted(glob.glob(C+'/P*'))[::16][:24]
json.dump([os.path.basename(f) for f in sample],open(os.path.join(R,'corpus-sample.json'),'w'))
from concurrent.futures import ThreadPoolExecutor
def j(x):
    f,b,k=x
    a=[BIN[b],'opt','--profile','full','--dialect','f5-irules',f] if k=='opt' else [BIN[b],'callgraph','--json','--dialect','f5-irules',f]
    t0=time.time(); p=subprocess.run(a,capture_output=True,text=True,timeout=600)
    return os.path.basename(f),b,k,dict(rc=p.returncode,out=p.stdout,wall=round(time.time()-t0,1))
res={}
with ThreadPoolExecutor(3) as ex:
    for f,b,k,r in ex.map(j,[(f,b,k) for f in sample for b in BIN for k in ('opt','cg')]):
        res.setdefault(f,{}).setdefault(b,{})[k]=r
json.dump(res,open(os.path.join(R,'corpus-optcg.json'),'w'))
print('corpus done',len(sample))
