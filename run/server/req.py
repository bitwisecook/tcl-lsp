# seconds of each request in a big folder, after the start-up scan, and again after an edit
import sys,os,time
sys.argv,A=[sys.argv[0],sys.argv[1],'0'],sys.argv
exec(open('/tmp/steward-t0.py').read().split('random.seed')[0])
def cpu(p):
    f=open(f'/proc/{p}/stat').read().rsplit(')',1)[1].split();return (int(f[11])+int(f[12]))/100
W=[tuple(x.split(':')) for x in A[3].split(',')]
b=A[2];s=lsp.S(b,D);p=s.p.pid;t0=time.time()
def idle():
    q=cpu(p);n=0
    while n<3:
        time.sleep(.5);c=cpu(p);n=n+1 if c-q<.03 else 0;q=c
    return q
s.open(W[0][0],T[W[0][0]]);c=idle();print(b,f'scan cpu {c:.0f} wall {time.time()-t0:.0f}',flush=True)
for i,(q,n) in enumerate(W):
    if i:s.open(q,T[q]);idle()
    t=T[q];at=next(a for (g,a,m) in S if g==q and m==n);r=[]
    def ask(l,m,x={}):
        c0=cpu(p);t0=time.time();e=s.rq('textDocument/'+m,{'textDocument':{'uri':s.u(q)},'position':lsp.pos(t,at),**x},300);r.append(f"{l} {time.time()-t0:.2f}/{cpu(p)-c0:.2f}{' '+str(e)[:60] if isinstance(e,dict) and ('error' in e or 'timeout' in e) else ''}")
    for k in ('','2'):
        ask('hover'+k,'hover');ask('def'+k,'definition');ask('refs'+k,'references',{'context':{'includeDeclaration':True}});ask('sym'+k,'documentSymbol')
    for k in range(2):
        t2=T[q]+'\n#'+'x'*k;c0=cpu(p);t0=time.time();s.change(q,t2);s.settle(q,120);w=time.time()-t0;idle();r.append(f'edit{k} diag {w:.2f} all cpu {cpu(p)-c0:.2f}')
        s.change(q,T[q]+'\n#y'+'z'*k);ask(f'hover after edit{k}','hover');idle()
    s.change(q,T[q]+'\nproc zork%d {} {return 1}\n'%i);c0=cpu(p);t0=time.time();s.settle(q,120);w=time.time()-t0;idle();r.append(f'edit proc diag {w:.2f} all cpu {cpu(p)-c0:.2f}')
    print('  ',q,n,r,flush=True)
s.close()
