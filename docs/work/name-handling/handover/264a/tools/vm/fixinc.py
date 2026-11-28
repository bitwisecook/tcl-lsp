#!/usr/bin/env python3
"""fixinc.py PLACED.tsv : recompute include paths in placed files from their tcl-vm sources; add unit_prelude import."""
import sys,re,os,subprocess
R='/home/user/tcl-lsp/rust'
T=os.path.dirname(__file__)
pat=re.compile(r'(include(?:_str|_bytes)?!\(\s*)"([^"]+)"')
for line in open(sys.argv[1]):
    mod,src,inline,dst=line.rstrip('\n').split('\t')
    srcpath=R+'/tcl-vm/src/'+src
    if inline:
        text=subprocess.run(['python3',T+'/extract.py',srcpath,inline],capture_output=True,text=True).stdout
        base=os.path.dirname(srcpath)  # include! paths resolve relative to the file containing them
    else:
        text=open(srcpath).read(); base=os.path.dirname(srcpath)
    orig=[m.group(2) for m in pat.finditer(text)]
    s=open(dst).read()
    ms=list(pat.finditer(s))
    if len(ms)==len(orig):
        out=[];i=0
        for m,o in zip(ms,orig):
            absp=os.path.normpath(os.path.join(base,o))
            rel=os.path.relpath(absp,os.path.dirname(dst))
            out.append(s[i:m.start()]+m.group(1)+'"'+rel+'"'); i=m.end()
        out.append(s[i:]); s=''.join(out)
    else:
        print('include count mismatch',dst)
    if 'unit_prelude' not in s:
        if 'use crate::prelude::*;' in s:
            s=s.replace('use crate::prelude::*;','use crate::prelude::*;\n#[allow(unused_imports)]\nuse crate::unit_prelude::*;',1)
        else:
            # after the //! header block
            m=re.search(r'(?m)^(?!//)',s[s.find('SPDX'):]) 
            idx=s.find('\n\n',s.find('SPDX'))+2
            s=s[:idx]+'#[allow(unused_imports)]\nuse crate::prelude::*;\n#[allow(unused_imports)]\nuse crate::unit_prelude::*;\n'+s[idx:]
    open(dst,'w').write(s)
