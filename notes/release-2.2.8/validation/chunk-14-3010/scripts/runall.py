#!/usr/bin/env python3
"""Run the CLI on every fixture for fixed and base.
 - diag: one batched invocation per binary over all fixtures (per-file results are independent; verified in README)
 - diag-single: per-file diag for the stress fixtures + a sample (timing)
 - opt: per-file `opt --profile full` for cond-form c141 fixtures and all c149 fixtures
 - cg : per-file callgraph --json for all c149 fixtures
Records wall and CPU seconds per run."""
import sys, os, json, subprocess, time, resource
from concurrent.futures import ThreadPoolExecutor
HERE=os.path.dirname(os.path.abspath(__file__)); FIX=os.path.join(HERE,'..','fixtures'); RES=os.path.join(HERE,'..','results')
BIN={'fixed':'/home/user/rc/target/debug/tcl','base':'/home/user/rc4/target/debug/tcl'}
M=json.load(open(os.path.join(FIX,'manifest.json')))
def run(args, timeout=300):
    t=time.time()
    p=subprocess.Popen(args,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
    try:
        out,err=p.communicate(timeout=timeout); rc=p.returncode
    except subprocess.TimeoutExpired:
        p.kill(); out,err=p.communicate(); rc='TIMEOUT'
    return dict(rc=rc,out=out,err=err[-1500:],wall=round(time.time()-t,2))
def cpu(f):
    # approximate with /usr/bin/time-less accounting: use wait4 via resource children delta is racy in threads; use `time` builtin instead
    pass
def timed(args,timeout=300):
    r=run(['/usr/bin/env','bash','-c','TIMEFORMAT=%U+%S; time "$@"','x']+args,timeout)
    # time output is last line of stderr
    lines=r['err'].strip().splitlines()
    try:
        u,s=lines[-1].split('+'); r['cpu']=round(float(u)+float(s),2); r['err']='\n'.join(lines[:-1])
    except Exception: r['cpu']=None
    return r
def path(f): return os.path.join(FIX,f+'.irul')
ids=sorted(M)
which=sys.argv[1] if len(sys.argv)>1 else 'all'
out={}
if which in('all','diag'):
    for b in BIN:
        r=timed([BIN[b],'diag','--json','--dialect','f5-irules']+[path(i) for i in ids],timeout=1500)
        out.setdefault('diag',{})[b]=r
        print('diag',b,r['rc'],r['wall'],r['cpu'],flush=True)
    json.dump(out['diag'],open(os.path.join(RES,'diag-batch.json'),'w'))
if which in('all','single'):
    sing=[i for i in ids if '_t0' in i or i.startswith('c149_t') or i.startswith('c141_t')][:30]
    jobs=[(i,b) for i in sing for b in BIN]
    def j(x):
        i,b=x; return i,b,timed([BIN[b],'diag','--json','--dialect','f5-irules',path(i)])
    res={}
    with ThreadPoolExecutor(2) as ex:
        for i,b,r in ex.map(j,jobs): res.setdefault(i,{})[b]=r
    json.dump(res,open(os.path.join(RES,'diag-single.json'),'w'))
    print('single done',flush=True)
if which in('all','opt'):
    cond=[i for i in ids if M[i]['family']=='c141' and M[i].get('form')=='cond']
    sel=[i for i in ids if M[i]['family']=='c149'] + [i for k,i in enumerate(cond) if k%4==0 or 't_c' in i]
    jobs=[]
    for i in sel:
        for b in BIN:
            jobs.append((i,b,'opt'))
            if M[i]['family']=='c149': jobs.append((i,b,'cg'))
    def j(x):
        i,b,k=x
        a=[BIN[b],'opt','--profile','full','--dialect','f5-irules',path(i)] if k=='opt' else [BIN[b],'callgraph','--json','--dialect','f5-irules',path(i)]
        return i,b,k,timed(a)
    res={}
    with ThreadPoolExecutor(3) as ex:
        for i,b,k,r in ex.map(j,jobs): res.setdefault(i,{}).setdefault(b,{})[k]=r
    json.dump(res,open(os.path.join(RES,'opt-cg.json'),'w'))
    print('opt/cg done',len(sel),flush=True)
