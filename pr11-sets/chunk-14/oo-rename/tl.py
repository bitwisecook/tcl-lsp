"""tl.py SERVER_OLD SERVER_NEW MODULES_DIR [N_PER_KIND] : renames in Tcllib modules that OLD does and NEW refuses."""
import sys,re,random,time,pathlib,collections
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/tcl-probe')
import tcl_probe as T
old,new,root=sys.argv[1:4]; N=int(sys.argv[4]) if len(sys.argv)>4 else 6
mods=sorted(p for p in pathlib.Path(root).iterdir() if p.is_dir() and any(p.glob('*.tcl')))
random.seed(5); mods=random.sample(mods,int(sys.argv[5]) if len(sys.argv)>5 else 24)
PAT={'proc':r'(?m)^\s*proc\s+([\w:]+)','var':r'(?m)^\s*variable\s+(\w+)','loc':r'(?m)^\s+set\s+(\w+)\s'}
if 'oo' in sys.argv: PAT={'meth':r'(?m)^\s*(?:method|classmethod)\s+(\w+)','cls':r'(?m)^\s*(?:oo::class create|snit::type)\s+([\w:]+)','ovar':r'(?m)^\s*(?:my variable|variable)\s+(\w+)'}; mods=[p for p in sorted(pathlib.Path(root).iterdir()) if p.is_dir() and any(re.search(r'oo::class create|TclOO',f.read_text('utf-8','replace')) for f in p.glob('*.tcl'))]
ALL='ALL' in sys.argv
def job(mod):
    spots=[]
    fs=[f for f in sorted(mod.glob('*.tcl')) if f.name!='pkgIndex.tcl' and f.stat().st_size<200000]
    rnd=random.Random(str(mod.name))
    for k,p in PAT.items():
        a=[(f,m.end(1)-1) for f in fs for m in re.finditer(p,f.read_text('utf-8','replace'))]
        spots+=[(k,)+s for s in rnd.sample(a,min(N,len(a)))]
    out={}
    for tag,server in(('old',old),('new',new)):
        if ALL and tag=='old': continue
        with T.LspSession(mod,pathlib.Path(server),240) as s:
            uris={}
            for k,f,o in spots:
                t=f.read_text('utf-8','replace'); u=uris.get(f) or uris.setdefault(f,s.open(f,'tcl8.6'))
                l=t.count('\n',0,o); c=o-(t.rfind('\n',0,o)+1); t0=time.time()
                try: r=T.op_rename(s,u,{'line0':l,'col0':c},'zfreshq'); v=('refused',r['error']) if r.get('error') else ('ok',len(r['locations'])) if r['locations'] else ('none','')
                except Exception as e: v=('exc',repr(e)[:80])
                out[(k,f,l+1,c+1),tag]=v+(time.time()-t0,)
    return [(k,out.get((k,'old'),('ok',0,0)),out[k,'new']) for k in {a for a,_ in out}]
cnt=collections.Counter(); tm=[0,0]; mx=[0,0]
with ThreadPoolExecutor(3) as pool:
    for res in pool.map(job,mods):
        for (k,f,l,c),a,b in sorted(res,key=lambda r:str(r[0])):
            cnt[k,a[0],b[0]]+=1; tm[0]+=a[2]; tm[1]+=b[2]; mx=[max(mx[0],a[2]),max(mx[1],b[2])]
            if (b[0]!='ok') if ALL else a[0]!=b[0]: print(k,f'{f.parent.name}/{f.name}:{l}:{c}',a[:2] if a[0]!='ok' else 'ok',b[0],str(b[1])[:330],flush=True)
print(cnt); print('time',tm,'max',mx)
