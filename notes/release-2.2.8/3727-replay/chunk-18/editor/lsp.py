"""small LSP driver: from lsp import S"""
import sys,os,tempfile,json,time
sys.path.insert(0,os.environ['LSP_CLIENT'])
import lsp_client as L
class S:
    def __init__(s,b,files,packs=None,settings=None):
        s.root=tempfile.mkdtemp(prefix='lr-'); s.f={}
        for n,t in {**files,**(packs or {})}.items():
            p=os.path.join(s.root,n); os.makedirs(os.path.dirname(p),exist_ok=True); open(p,'w').write(t)
        s.c=L.LspClient(s.root,[b]); s.c.start(); L.initialize(s.c); s.c.wait_for_workspace_scan(60)
        for n in files: s.f[n]=L.open_document(s.c,os.path.join(s.root,n))
        time.sleep(2)
    def diags(s,n):
        r=s.c.wait_for_diagnostics(s.f[n][0],30); time.sleep(1); r=s.c.wait_for_diagnostics(s.f[n][0],5); r=(r or {}).get('diagnostics',[])
        return [(d.get('code'),d['range']['start']['line']+1,d['range']['start']['character']+1,d['message'][:80]) for d in r]
    def pos(s,n,needle,off=0,nth=0):
        t=s.f[n][1]; i=-1
        for _ in range(nth+1): i=t.index(needle,i+1)
        i+=off; l=t.count('\n',0,i); return {"line":l,"character":i-(t.rfind('\n',0,i)+1)}
    def req(s,m,n,p=None,**k):
        d={"textDocument":{"uri":s.f[n][0]}}
        if p: d["position"]=p
        d.update(k)
        try: return s.c.send_request(m,d,timeout=30)
        except Exception as e: return repr(e)[:300]
    def rename(s,n,p,new='fresh'):
        r=s.req('textDocument/rename',n,p,newName=new)
        if not isinstance(r,dict): return r,None
        out={}
        ch=dict(r.get('changes') or {})
        for dc in r.get('documentChanges') or []: ch.setdefault(dc['textDocument']['uri'],[]).extend(dc['edits'])
        for k,(u,t) in s.f.items():
            ls=t.split('\n'); off=[0]
            for l in ls: off.append(off[-1]+len(l)+1)
            for e in sorted(ch.get(u,[]),key=lambda e:(-e['range']['start']['line'],-e['range']['start']['character'])):
                a=off[e['range']['start']['line']]+e['range']['start']['character']; z=off[e['range']['end']['line']]+e['range']['end']['character']; t=t[:a]+e['newText']+t[z:]
            out[k]=t
        return None,out
    def close(s): s.c.shutdown()
