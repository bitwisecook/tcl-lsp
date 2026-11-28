import os,re
D='/home/user/tcl-lsp/rust/tcl-compiler-it/tests/p06_draft/unit_p06/'
def has(p): return '#[test]' in open(p).read()
for sub in ['declaration_flow','materialized_footprint']:
    d=D+sub
    if os.path.isdir(d):
        for f in os.listdir(d):
            if not has(d+'/'+f):
                os.remove(d+'/'+f)
                t=open(D+sub+'.rs').read()
                t=re.sub(r'^mod %s;\n'%f[:-3],'',t,flags=re.M)
                open(D+sub+'.rs','w').write(t)
        if not os.listdir(d): os.rmdir(d)
for f in os.listdir(D):
    p=D+f
    if f.endswith('.rs') and f!='mod.rs' and not has(p) and not os.path.isdir(p[:-3]):
        os.remove(p); print('rm',f)
