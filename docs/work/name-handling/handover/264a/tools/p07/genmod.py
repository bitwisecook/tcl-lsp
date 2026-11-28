import os
D='/home/user/tcl-lsp/rust/tcl-compiler-it/tests/p07_draft/unit_p07/'
HDR=open('/home/user/tcl-lsp/rust/tcl-compiler-it/tests/it_4/unit_p07/mod.rs').read().split('\nmod optimiser;')[0]
for top in ('optimiser','registry_invocation'):
    mods=sorted(f[:-3] for f in os.listdir(D+top) if f.endswith('.rs') and f!='mod.rs')
    lic=HDR.split('\n//!')[0]
    open(D+top+'/mod.rs','w').write(lic.rstrip('\n')+'\n\n//! Moved from `tcl-compiler/src/%s` (item 264a).\n\n'%top+''.join('mod %s;\n'%m for m in mods))
open(D+'mod.rs','w').write(HDR.rstrip('\n')+'\n\nmod optimiser;\nmod registry_invocation;\n')
