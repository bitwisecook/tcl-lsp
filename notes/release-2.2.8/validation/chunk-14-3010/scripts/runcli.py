#!/usr/bin/env python3
"""Run CLI probes (diag json, callgraph json, opt full) on fixed+base for each fixture.
usage: runcli.py FIXDIR OUTJSON [--tclsuffix]  ; dialect f5-irules unless file ends .tcl"""
import sys, os, json, subprocess, time, glob
from concurrent.futures import ThreadPoolExecutor
BIN={'fixed':'/home/user/rc/target/debug/tcl','base':'/home/user/rc4/target/debug/tcl'}
def run(args, timeout=60):
    t=time.time()
    try:
        p=subprocess.run(args,capture_output=True,text=True,timeout=timeout)
        return dict(rc=p.returncode,out=p.stdout,err=p.stderr[-2000:],t=round(time.time()-t,3))
    except subprocess.TimeoutExpired:
        return dict(rc='TIMEOUT',out='',err='',t=round(time.time()-t,3))
def one(job):
    f,b=job
    d='f5-irules' if f.endswith('.irul') else 'tcl8.6'
    r={}
    r['diag']=run([BIN[b],'diag','--json','--dialect',d,f])
    r['cg']=run([BIN[b],'callgraph','--json','--dialect',d,f])
    r['opt']=run([BIN[b],'opt','--profile','full','--dialect',d,f])
    return f,b,r
files=sorted(glob.glob(os.path.join(sys.argv[1],'*.irul'))+glob.glob(os.path.join(sys.argv[1],'*.tcl')))
jobs=[(f,b) for f in files for b in BIN]
res={}
with ThreadPoolExecutor(3) as ex:
    for f,b,r in ex.map(one,jobs):
        res.setdefault(os.path.basename(f),{})[b]=r
json.dump(res,open(sys.argv[2],'w'),indent=1)
slow=[(k,b,s,v['t']) for k,vv in res.items() for b,x in vv.items() for s,v in x.items() if v['t']>5 or v['rc']=='TIMEOUT']
print(len(files),'files; slow/timeouts:',slow)
