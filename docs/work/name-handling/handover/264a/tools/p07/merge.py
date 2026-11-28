import os,sys,re,json
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import rsitems
S=os.path.dirname(os.path.abspath(__file__))
D='/home/user/tcl-lsp/rust/tcl-compiler-it/tests/p07_draft/unit_p07/'
def strip_tests(text):
    out=[]
    for s,e,x in rsitems.items(text):
        if rsitems.test_name(x): continue
        out.append(x)
    return ''.join(out)
done=[]
for f in sorted(os.listdir(S+'/rw')):
    add=open(S+'/rw/'+f).read()
    if f=='command_binding_tests_helpers.rs':
        p=D+'command_binding_tests.rs'
        open(p,'a').write(add); done.append(p); continue
    if f.endswith('_WHOLE.rs'):
        rel=f[:-len('_WHOLE.rs')].replace('__','/')+'.rs'
        open(D+rel,'w').write(add); done.append(rel); continue
    rel=f[:-len('_add.rs')].replace('__','/')+'.rs'
    p=D+rel
    if not os.path.exists(p):
        base=strip_tests(open(S+'/full/'+rel).read())
        open(p,'w').write(base.rstrip('\n')+'\n')
    open(p,'a').write(add)
    done.append(rel)
# child mods of command_binding_tests
t=open(D+'command_binding_tests.rs').read()
for c in ['cfg_lattice','compilation_lookup_advice','evaluated_bodies','module_bindings','mutation_summary','source_walk']:
    if os.path.exists(D+'command_binding_tests/%s.rs'%c) and ('mod %s;'%c) not in t:
        t=t.replace('mod cfg_lattice;','mod cfg_lattice;\nmod %s;'%c,1) if c!='cfg_lattice' else t
open(D+'command_binding_tests.rs','w').write(t)
print(len(done))
