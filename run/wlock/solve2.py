"""solve2.py NEW OLD: best of 3 CPU seconds of tcl diag, alone, in turns; the files marked + got a procedure whose hidden code is a T100 of #3689, so that NEW solves them twice."""
import os,subprocess,sys
T='/tmp/steward/tcllib-src/modules/';os.makedirs('/tmp/r/s2',exist_ok=True)
X='\nproc zzhidden {} {\n  set a [gets stdin]\n  eval [append a x]\n}\n'
def t(b,p):
    q=subprocess.Popen(['/home/user/bin/tcl-'+b,'diag','--dialect','tcl8.6',p],stdout=-1,stderr=-3);o=q.stdout.read();_,_,r=os.wait4(q.pid,0);q.returncode=0;return r.ru_utime+r.ru_stime,o.count(b' T100 ')
for x in 'struct/graph1 comm/comm math/statistics practcl/practcl snit/main2 mime/mime amazon-s3/S3'.split():
    for plus in(0,1):
        p=T+x+'.tcl'
        if plus:
            s=open(p,errors='surrogateescape').read()+X;p='/tmp/r/s2/'+os.path.basename(x)+'.tcl';open(p,'w',errors='surrogateescape').write(s)
        m={b:(99,0) for b in sys.argv[1:]}
        for _ in range(3):
            for b in m:m[b]=min(m[b],t(b,p))
        print(f'{x+" +"*plus:22}',' '.join(f'{b} {v[0]:.2f} s (T100: {v[1]})' for b,v in m.items()),flush=True)
