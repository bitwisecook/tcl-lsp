import json,os,re
S=os.path.dirname(os.path.abspath(__file__))
SRC='/home/user/tcl-lsp/rust/tcl-compiler/src/'
D='/home/user/tcl-lsp/rust/tcl-compiler-it/tests/p06_draft/unit_p06/'
r=json.load(open(S+'/report.json'))
pairs={v['out']:v['file'] for v in r.values()}
pairs.update({'declaration_flow.rs':'command_binding/declaration_flow/tests.rs','materialized_footprint.rs':'command_binding/materialized_footprint/tests.rs'})
n=0
for out,f in pairs.items():
    p=D+out
    if not os.path.exists(p): continue
    t=open(p).read()
    sd=os.path.dirname(SRC+f); nd=os.path.dirname(p)
    def fix(m):
        global n
        rel=m.group(2)
        if rel.startswith('/') or rel.startswith('concat'): return m.group(0)
        a=os.path.normpath(os.path.join(sd,rel))
        if not os.path.exists(a): return m.group(0)
        n+=1
        return m.group(1)+'"'+os.path.relpath(a,nd)+'"'
    t2=re.sub(r'(include_(?:str|bytes)!\(\s*)"([^"]+)"',fix,t)
    if t2!=t: open(p,'w').write(t2)
print(n)
