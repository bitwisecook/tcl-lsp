#!/usr/bin/env python3
"""per-file `tcl diag --json` with timeout and CPU accounting. usage: corpus_pf.py base|fixed subdir dialect [workers]"""
import sys, os, json, subprocess, time, resource, concurrent.futures as cf
K='/tmp/claude-0/s/252694261972/scratchpad/keep'
HERE=os.path.dirname(os.path.abspath(__file__)); b,sub,dialect=sys.argv[1:4]; W=int(sys.argv[4]) if len(sys.argv)>4 else 2
d=os.path.join(HERE,'..','fixtures','corpus',sub)
files=sorted(os.listdir(d))
def run(fn):
    p=os.path.join(d,fn); t=time.time()
    pr=subprocess.Popen([f'{K}/{b}-3078/tcl','diag','--dialect',dialect,'--json',p],stdout=subprocess.PIPE,stderr=subprocess.PIPE)
    try:
        out,err=pr.communicate(timeout=180); to=False
    except subprocess.TimeoutExpired:
        pr.kill(); out,err=pr.communicate(); to=True
    # rusage of the child via wait4 is not available after communicate; use /proc-less approximation via resource of children delta
    return fn,to,round(time.time()-t,2),pr.returncode,out.decode(errors='replace')
res=[]
r0=resource.getrusage(resource.RUSAGE_CHILDREN)
with cf.ThreadPoolExecutor(W) as ex:
    for fn,to,wall,rc,out in ex.map(run,files):
        try: dg=json.loads(out)[0]['diagnostics']
        except Exception: dg=None
        res.append({'file':fn,'timeout':to,'wall':wall,'rc':rc,'diags':dg})
r1=resource.getrusage(resource.RUSAGE_CHILDREN)
os.makedirs(os.path.join(HERE,'..','raw','corpus'),exist_ok=True)
json.dump({'cpu_user':round(r1.ru_utime-r0.ru_utime,1),'cpu_sys':round(r1.ru_stime-r0.ru_stime,1),'files':res},open(os.path.join(HERE,'..','raw','corpus',f'pf-{b}-{sub}.json'),'w'))
print(b,sub,len(files),'timeouts',sum(x['timeout'] for x in res),'cpu',round(r1.ru_utime-r0.ru_utime+r1.ru_stime-r0.ru_stime,1))
