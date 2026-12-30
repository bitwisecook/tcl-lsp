#!/usr/bin/env python3
"""Run Tcl's oo test files, in groups that are split when one aborts.

TCLVM=... RUN_SCRIPT=... TCLSRC=<dir with tcl8.6.18, tcl9.0.5, tcl9.1.0> \\
    GROUP=25 J=3 suite.py OUT.json vm|rt|c 8.6 9.0 9.1

TCLVM is a release build of tcl-vm-cli. RUN_SCRIPT is
`cargo build --release --features engine --example run_script` in runtime/rust,
built with TCL_TOMMATH_DIR. In a group of more than one, a skipped test counts as passed.
"""
import os, re, subprocess, sys, json
from concurrent.futures import ThreadPoolExecutor
HERE=os.path.dirname(os.path.abspath(__file__)); T=os.environ['TCLSRC']
SRC={'8.6':'8.6.18','9.0':'9.0.5','9.1':'9.1.0'}
CMD={'vm':lambda v:[os.environ['TCLVM'],'--tcl-version',v],'rt':lambda v:[os.environ['RUN_SCRIPT'],'--quiet','--tcl-version',v],'c':lambda v:['tclsh'+v]}
out,eng,*vers=sys.argv[1:]
res={}
def one(a,raw=False):
    v,f,name=a; d=f'{T}/tcl{SRC[v]}'
    e=dict(os.environ,TCLL=d+'/library',TCL_LIBRARY=d+'/library',OOT=f'{d}/tests/{f}',OOA='-match {'+name+'} -verbose {body error}',LC_ALL='C.UTF-8')
    try:
        p=subprocess.run(CMD[eng](v)+[HERE+'/drv.tcl'],capture_output=True,text=True,errors='replace',env=e,timeout=60,cwd=os.environ.get('TMPDIR','/tmp')); o=p.stdout+p.stderr
    except subprocess.TimeoutExpired: return a,(None if raw else 'timeout'),''
    m=re.search(r'Total\s+(\d+)\s+Passed\s+(\d+)\s+Skipped\s+(\d+)\s+Failed\s+(\d+)',o)
    if raw:
        if not m: return a,None,''
        fs={n:'fail' for n in re.findall(r'^==== (\S+) .*FAILED$',o,re.M)}
        if len(fs)!=int(m[4]): return a,None,''
        if int(m[3]): fs['#skipped']=m[3]
        return a,fs,o
    if not m: return a,'abort',o[-600:]
    if int(m[4]): return a,'fail',o[:1500]
    return a,('pass' if int(m[2]) else 'skip'),''
jobs=[]
for v in vers:
    for f in ('oo.test','ooNext2.test','ooProp.test','ooUtil.test'):
        p=f'{T}/tcl{SRC[v]}/tests/{f}'
        if os.path.exists(p):
            jobs+=[(v,f,n) for n in dict.fromkeys(re.findall(r'^\s*test\s+(\S+)',open(p,encoding='utf8').read(),re.M))]
G=int(os.environ.get('GROUP','1'))
def group(js):
    v,f,_=js[0]
    if len(js)==1: return [one(js[0])]
    a,st,t=one((v,f,' '.join(j[2] for j in js)),raw=True)
    if st is None: h=len(js)//2; return group(js[:h])+group(js[h:])
    return [(j,st.get(j[2],'pass'),t if j[2] in st else '') for j in js]
by={}
for j in jobs: by.setdefault(j[:2],[]).append(j)
jobs=[b[i:i+G] for b in by.values() for i in range(0,len(b),G)]
with ThreadPoolExecutor(int(os.environ.get('J','4'))) as ex:
    for r in ex.map(group,jobs):
        for (v,f,n),s,t in r: res[f'{v} {f} {n}']=[s,t]
json.dump(res,open(out,'w'),indent=0)
from collections import Counter
c={}
for k,(s,_) in res.items(): c.setdefault(' '.join(k.split()[:2]),Counter())[s]+=1
for k,v in c.items(): print(eng,k,dict(v))
