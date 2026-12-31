# processor seconds: the start-up scan until idle, then each rename, first and again
import sys,os,time
sys.argv,A=[sys.argv[0],sys.argv[1],'0'],sys.argv
exec(open('/tmp/steward-t0.py').read().split('random.seed')[0])
def cpu(p):
    f=open(f'/proc/{p}/stat').read().rsplit(')',1)[1].split();return (int(f[11])+int(f[12]))/100
W=[('ioCmd.test','foo'),('fCmd.test','cleanup'),('set-old.test','foo'),('assemble.test','x')] if len(A)<4 else [tuple(x.split(':')) for x in A[3].split(',')]
b=A[2];s=lsp.S(b,D);p=s.p.pid;f=W[0][0];s.open(f,T[f]);t0=time.time()
def idle():
    q=cpu(p);n=0
    while n<3:
        time.sleep(1);c=cpu(p);n=n+1 if c-q<.05 else 0;q=c
    return q
c0=idle();r=[f'scan cpu {c0:.0f} wall {time.time()-t0:.0f}']
for q,n in W:
    if q!=f:s.open(q,T[q]);c0=idle()
    at=next(a for (g,a,m) in S if g==q and m==n)
    for k in (1,2):
        t0=time.time();c0=cpu(p);e=s.rq('textDocument/rename',{'textDocument':{'uri':s.u(q)},'position':lsp.pos(T[q],at),'newName':n+'Zq'},300);c1=cpu(p);r.append(f"{n}@{q} cpu {c1-c0:.1f} wall {time.time()-t0:.1f} {'ref' if e and 'error' in e else 'TIMEOUT' if e and 'timeout' in e else 'ok' if e else 'null'}")
print(b,r,flush=True);s.close()
