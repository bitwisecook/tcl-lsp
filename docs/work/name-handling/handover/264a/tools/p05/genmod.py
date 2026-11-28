import os
D='/home/user/tcl-lsp/rust/tcl-compiler-it/tests/it_2/unit_p05/'
mods=sorted(f[:-3] for f in os.listdir(D) if f.endswith('.rs') and f!='mod.rs' and not f.endswith('_corpus.rs'))
t=open(D+'mod.rs').read()
i=t.find('\nmod ')
if i>=0: t=t[:i+1]
t=t.rstrip('\n')+'\n\n'+''.join('mod %s;\n'%m for m in mods)
open(D+'mod.rs','w').write(t)
R='/home/user/tcl-lsp/rust/tcl-compiler-it/tests/p05_draft/main.rs'
m=open(R).read()
a=m.index('mod unit_p05 {')+len('mod unit_p05 {\n'); b=m.index('\n}\n',a)
m=m[:a]+'\n'.join('    mod %s;'%x for x in mods)+m[b:]
open(R,'w').write(m)
print(len(mods))
