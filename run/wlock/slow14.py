"""slow14.py NEW OLD: best of 5 CPU seconds, alone, in turns, for the files that looked slower in tcllib4.py"""
import os,subprocess,sys
def t(b,c,p):
    q=subprocess.Popen(['/home/user/bin/tcl-'+b,c,'--dialect','tcl8.6',p],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL);_,_,r=os.wait4(q.pid,0);q.returncode=0;return r.ru_utime+r.ru_stime
import glob
def full(s):
    for d in('src','wide'):
        g=f'/tmp/steward/tcllib-{d}/{s}'
        if os.path.exists(g):return g
L=[('opt',x) for x in 'clay/clay.test math/optimize struct/graph_tcl struct/tree1 struct/graph1 math/exact struct/list docstrip/docstrip_util struct/tree_tcl snit/main2 ftp/ftp'.split()]+[('minify',x) for x in 'snit/main2 ftp/ftp snit/main1'.split()]+[('diag',x) for x in 'snit/main2 ftp/ftp struct/graph_tcl'.split()]
for c,x in L:
    p=full(f'modules/{x}.tcl');m={b:9e9 for b in sys.argv[1:]}
    for _ in range(5):
        for b in m:m[b]=min(m[b],t(b,c,p))
    v=list(m.values());print(f'{c:7}{x:24}',' '.join(f'{b} {s:.2f}' for b,s in m.items()),f'{v[0]/v[1]:.2f}x',flush=True)
