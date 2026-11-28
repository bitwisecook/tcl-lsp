import json,os,sys,shutil,re
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import rsitems
S=os.path.dirname(os.path.abspath(__file__))
P='/home/user/tcl-lsp/rust/tcl-compiler-it/tests/p06_draft/pend/'
pend=json.load(open(S+'/pending_v1.json'))
want={k.split('unit_p06/')[1]:set(v) for k,v in pend.items()}
shutil.rmtree(P,ignore_errors=True)
for root,ds,fs in os.walk(S+'/full'):
    for fn in fs:
        rel=os.path.relpath(os.path.join(root,fn),S+'/full')
        t=open(os.path.join(root,fn)).read()
        names=want.get(rel,set())
        out=[]
        for s,e,x in rsitems.items(t):
            tn=rsitems.test_name(x)
            if tn and tn not in names: continue
            out.append(x)
        t=''.join(out)
        if '#[test]' not in t and rel not in ('declaration_flow.rs','materialized_footprint.rs'): continue
        os.makedirs(os.path.dirname(P+rel),exist_ok=True)
        open(P+rel,'w').write(t)
mods=sorted(f[:-3] for f in os.listdir(P) if f.endswith('.rs'))
R='/home/user/tcl-lsp/rust/tcl-compiler-it/tests/p06_draft/main.rs'
m=open(R).read()
if 'mod pend' in m:
    a=m.index('#[path = "pend"]'); b=m.index('}\n',a)+2; m=m[:a]+m[b:]
m=m.replace('fn install_surfaces','#[path = "pend"]\nmod pend {\n'+''.join('    mod %s;\n'%x for x in mods)+'}\n\nfn install_surfaces')
open(R,'w').write(m)
print(len(mods), sum(open(os.path.join(r,f)).read().count('#[test]') for r,d,fs in os.walk(P) for f in fs))
