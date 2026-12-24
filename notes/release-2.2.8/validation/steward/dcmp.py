# dcmp.py V server cli FILES…: diagnostics published by the server against `tcl diag`, per file
import sys,os,time,json,subprocess;from lsp import *
from concurrent.futures import ThreadPoolExecutor
NC=os.path.expanduser('~/src/tcl-lsp-steward/run/noconf')
def key(x):return x
def srv(b,V,fs,root):
    """each file is opened alone under an empty root, so that no other file takes part; the last publication counts"""
    import tempfile
    d=os.path.realpath(tempfile.mkdtemp())
    if os.path.isdir(root+'/.tcl-lsp'):subprocess.run(['cp','-r',root+'/.tcl-lsp',d])
    s=S(b,d,{'dialect':'tcl'+V});o={}
    for i,f in enumerate(fs):
        g=f'f{i}.tcl';u=s.u(g);s.open(g,open(f,errors='replace').read());t0=time.time();n=0
        P=lambda:[n for n in s.notes if n.get('method')=='textDocument/publishDiagnostics' and n['params']['uri']==u]
        while time.time()-t0<25:
            time.sleep(.05);p=P()
            if len(p)>=2 or (p and time.time()-t0>4) or s.dead:break
        p=P();o[f]=sorted((str(x.get('code')),x['range']['start']['line']+1) for x in p[-1]['params']['diagnostics']) if p else None
        s.nt('textDocument/didClose',{'textDocument':{'uri':u}});s.notes=[]
        if s.dead:break
    s.close();return {**{f:None for f in fs},**o}
def cli(b,V,f):
    r=subprocess.run([os.path.expanduser('~/src/tcl-lsp-steward/bin/tcl-')+b,'diag','--json','--dialect','tcl'+V,f],capture_output=True,text=True,env={**os.environ,'XDG_CONFIG_HOME':NC},cwd=os.path.dirname(f))
    return sorted((x['code'],x['line']) for F in json.loads(r.stdout) for x in F['diagnostics'])
if __name__=='__main__':
    V,sb,cb=sys.argv[1:4];fs=[os.path.realpath(f) for f in sys.argv[4:]];root=os.path.dirname(fs[0])
    ch=[fs[i::4] for i in range(4)]
    with ThreadPoolExecutor(4) as e:R={}; [R.update(x) for x in e.map(lambda c:srv(sb,V,c,root),[c for c in ch if c])]
    with ThreadPoolExecutor(4) as e:Q=dict(zip(fs,e.map(lambda f:cli(cb,V,f),fs)))
    import collections;C=collections.Counter();ex={}
    for f in fs:
        if R[f] is None:C['none']+=1;ex.setdefault('none',f);continue
        a,b=collections.Counter(R[f]),collections.Counter(Q[f])
        for k,n in (b-a).items():C['only cli '+k[0]]+=n;ex.setdefault('only cli '+k[0],[]).append((os.path.basename(f),k[1]))
        for k,n in (a-b).items():C['only srv '+k[0]]+=n;ex.setdefault('only srv '+k[0],[]).append((os.path.basename(f),k[1]))
    print(sb,V,len(fs),'files',dict(C))
    for k in ex:print('  ',k,ex[k][:8] if isinstance(ex[k],list) else ex[k])
