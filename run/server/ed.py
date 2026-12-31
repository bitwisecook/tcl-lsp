# edits once a second in FILE, no rename: how long hover, completion and diagnostics take
import sys,os,time
sys.argv,A=[sys.argv[0],sys.argv[1],'0'],sys.argv
exec(open('/tmp/steward-t0.py').read().split('random.seed')[0])
def cpu(p):
    f=open(f'/proc/{p}/stat').read().rsplit(')',1)[1].split();return (int(f[11])+int(f[12]))/100
q=A[2]
for b in A[3:]:
    s=lsp.S(b,D);p=s.p.pid;s.open(q,T[q]);c=cpu(p);k=0
    while k<4:time.sleep(1);d=cpu(p);k=k+1 if d-c<.05 else 0;c=d
    for kind,tail in (('comment','\n#%d'),('proc','\nproc zq%d {} {join a b}')):
        W={'hover':[],'compl':[],'diag':[]};c0=cpu(p);T0=time.time()
        for i in range(25):
            s.change(q,T[q]+tail%i)
            for m,n in (('hover','textDocument/hover'),('compl','textDocument/completion')):
                t0=time.time();s.rq(n,{'textDocument':{'uri':s.u(q)},'position':{'line':40,'character':6}},60);W[m].append(time.time()-t0)
            t0=time.time();s.settle(q,60);W['diag'].append(time.time()-t0);time.sleep(1)
        print(b,kind,{m:(round(sorted(x)[12],2),round(max(x),2)) for m,x in W.items()},'cpu',round(cpu(p)-c0),'wall',round(time.time()-T0),flush=True)
    s.p.kill()
