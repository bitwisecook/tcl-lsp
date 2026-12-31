# python3 r7.py BUILD...: progs7: rename at |, run before and after; false W308 (program calls `go` without an unknown-method error)
import os,re,sys,collections,subprocess
from concurrent.futures import ThreadPoolExecutor
H=os.path.dirname(os.path.abspath(__file__));sys.path[:0]=[H,H+'/../wlsp'];import lsp;from progs7 import P
os.chdir(H+'/../wlsp');T=os.environ.get('TCLSH','/tmp/steward-sets/bin/tclsh8.6')
def run(t,i):
    f=f'/tmp/steward-r7-{i}.tcl';open(f,'w').write(t)
    try:p=subprocess.run([T,f],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL)
    finally:os.remove(f)
    return p.stdout.replace('"go"','"X"').replace('"run"','"X"').replace(' run',' X') if 0 else p.stdout,p.returncode
def work(a):
    b,w,ks=a;R=f'/tmp/steward-r7d-{b}-{w}';os.makedirs(R,exist_ok=True);s=lsp.S(b,R);out=[]
    for n,k in enumerate(ks):
        m=P[k];i=m.index('|');t=m[:i]+m[i+1:];o=run(t,f'{b}{w}');f=f'q{n}.tcl';s.open(f,t);s.settle(f)
        d=[x for x in (s.rq('textDocument/diagnostic',{'textDocument':{'uri':s.u(f)}}) or {}).get('items',[]) if x.get('code')=='W308']
        e=s.rq('textDocument/rename',{'textDocument':{'uri':s.u(f)},'position':lsp.pos(t,i),'newName':'run'});s.nt('textDocument/didClose',{'textDocument':{'uri':s.u(f)}})
        if o[1]:r='badprog'
        elif not e or 'error' in e or 'timeout' in e or 'dead' in e:r='refused'
        else:
            q=run(lsp.apply({f:t},e,s)[f],f'{b}{w}');z=lambda x:re.sub(r'unknown method "\w+"','unknown method',x)
            r='same' if (z(q[0]),q[1])==(z(o[0]),o[1]) else 'WRONG'
        out.append((k,r,bool(d) and 'unknown method' not in o[0]))
    s.close();return out
for b in sys.argv[1:]:
    ks=list(P);J=int(os.environ.get("J","6"))
    with ThreadPoolExecutor(J) as e:res=[x for l in e.map(work,[(b,w,ks[w::J]) for w in range(J)]) for x in l]
    c=collections.Counter((k.split('.')[0],r) for k,r,_ in res);print(b,len(res),dict(sorted(c.items())))
    g=lambda r:sorted(k for k,x,_ in res if x==r);W=g('WRONG');print('  WRONG',len(W),W[:40]);print('  bad',g('badprog')[:20]);fw=sorted(k for k,_,w in res if w);print('  false W308',len(fw),fw[:30])
