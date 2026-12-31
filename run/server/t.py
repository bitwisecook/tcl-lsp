import sys,os,re,glob,time,random
sys.path[:0]=['/tmp/steward-sets/run/wlsp'];import lsp
D=sys.argv[1].rstrip('/');N=int(sys.argv[2])
T={}
for p in glob.glob(D+'/**/*',recursive=True):
    if os.path.isfile(p) and p.endswith(('.tcl','.tm','.test')):
        try:T[os.path.relpath(p,D)]=open(p,encoding='utf-8').read()
        except Exception:pass
S=[(q,m.start(3),m[3]) for q,t in sorted(T.items()) for m in re.finditer(r'^[ \t]*(proc|method)[ \t]+((?:::)?[\w:]*?)(\w+)[ \t]+[\{\w]',t,re.M)]
random.seed(7);S=random.sample(S,min(N,len(S)))
for b in sys.argv[3:]:
    s=lsp.S(b,D);t0=time.time();s.open(S[0][0],T[S[0][0]]);s.settle(S[0][0]);r=[f'open {time.time()-t0:.1f}'];op={S[0][0]}
    for q,at,n in S:
        t0=time.time()
        if q not in op:s.open(q,T[q]);s.settle(q);op.add(q)
        t1=time.time()
        try:e=s.rq('textDocument/rename',{'textDocument':{'uri':s.u(q)},'position':lsp.pos(T[q],at),'newName':n+'Zq'})
        except Exception as x:e={'error':'EXC'+str(x)[:60]}
        r.append(f"{n}@{q} {t1-t0:.1f}+{time.time()-t1:.1f}{'r' if e and 'error' in e else ''}")
    s.close();print(b,r,flush=True)
