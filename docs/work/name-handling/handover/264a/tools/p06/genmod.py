import os
D='/home/user/tcl-lsp/rust/tcl-compiler-it/tests/p06_draft/unit_p06/'
mods=sorted(f[:-3] for f in os.listdir(D) if f.endswith('.rs') and f!='mod.rs')
R='/home/user/tcl-lsp/rust/tcl-compiler-it/tests/p06_draft/main.rs'
m=open(R).read()
a=m.index('mod unit_p06 {')+len('mod unit_p06 {\n'); b=m.index('}\n',a)
m=m[:a]+''.join('    mod %s;\n'%x for x in mods)+m[b:]
open(R,'w').write(m)
print(len(mods))
