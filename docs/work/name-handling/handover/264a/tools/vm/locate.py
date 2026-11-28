#!/usr/bin/env python3
"""locate.py MODPATH : print 'SRCFILE [INLINE]' for a tcl-vm module path (relative to rust/tcl-vm/src)."""
import sys,os,re
S='/home/user/tcl-lsp/rust/tcl-vm/src'
parts=sys.argv[1].split('::')
f='lib.rs'; d=''   # current file and its "child dir"
inline_chain=[]
for i,p in enumerate(parts):
    src=open(S+'/'+f).read()
    # inside inline chain? search within file text for mod p
    m=re.search(r'(#\[path = "([^"]+)"\]\s*)?(?:pub(?:\([^)]*\))? )?mod '+re.escape(p)+r'\s*([;{])',src)
    if not m: sys.exit('notfound '+p+' in '+f)
    if m.group(3)=='{':
        inline_chain.append(p); continue
    if inline_chain: sys.exit('nested file mod in inline: unsupported')
    base=os.path.dirname(f) if f!='lib.rs' else ''
    if f.endswith('mod.rs') or f=='lib.rs': cdir=base
    else: cdir=os.path.join(base,os.path.basename(f)[:-3])
    if m.group(2):
        nf=os.path.normpath(os.path.join(os.path.dirname(f) if f!='lib.rs' else '', m.group(2)))
        # path attrs in non-mod files are relative to the file's dir
    else:
        nf=os.path.join(cdir,p+'.rs')
        if not os.path.exists(S+'/'+nf): nf=os.path.join(cdir,p,'mod.rs')
    f=nf
if len(inline_chain)>1: print(f, '::'.join(inline_chain)); 
elif inline_chain: print(f, inline_chain[0])
else: print(f)
