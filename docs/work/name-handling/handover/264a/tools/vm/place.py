#!/usr/bin/env python3
"""place.py MODPATH SRCFILE [INLINE] : port tcl-vm test module MODPATH (e.g. interp::native_jim_lookup::tests),
whose code is SRCFILE (relative to rust/tcl-vm/src) or the inline `mod INLINE` inside SRCFILE, into
rust/tcl-vm-it/tests/it_5 as module MODPATH-with-last-segment `<last>_unit`, creating parent module files.
Prints the destination file."""
import sys,os,re,subprocess
T=os.path.dirname(__file__)
R='/home/user/tcl-lsp/rust'
mod,src=sys.argv[1],sys.argv[2]; inline=sys.argv[3] if len(sys.argv)>3 else None
parts=mod.split('::'); parents=parts[:-1]; leaf=parts[-1]+'_unit'
base=R+'/tcl-vm-it/tests/it_5'
# ensure parent chain
cur=base; decl=base+'/main.rs'
for p in parents:
    os.makedirs(cur,exist_ok=True); f=cur+'/'+p+'.rs'
    if not os.path.exists(f):
        hdr=open(R+'/tcl-vm-it/tests/it_5/prelude.rs').read().split('\n')[:17]
        open(f,'w').write('\n'.join(hdr)+'\n\n//! Tests moved from `tcl-vm`\'s `'+'::'.join(parents[:parents.index(p)+1])+'`.\n\n')
        s=open(decl).read()
        if not re.search(r'^mod '+p+';',s,re.M):
            open(decl,'a').write('mod '+p+';\n')
    decl=f; cur=cur+'/'+p
os.makedirs(cur,exist_ok=True)
dst=cur+'/'+leaf+'.rs'
srcpath=R+'/tcl-vm/src/'+src
tmp='/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/place_tmp.rs'
hdr='\n'.join(open(R+'/tcl-vm-it/tests/it_5/prelude.rs').read().split('\n')[:17])
if inline:
    body=subprocess.run(['python3',T+'/extract.py',srcpath,inline],capture_output=True,text=True,check=True).stdout
    body=re.sub(r'(?m)^    ','',body)
    text=hdr+'\n\n//! `'+mod+'`, through the VM\'s public API.\n\n'+body
    # inline module sits one directory deeper than its file
    srcdepth_extra=1
else:
    text=open(srcpath).read(); srcdepth_extra=0
# depth: src file dir relative to rust/ vs dst dir
srcdir=os.path.dirname(srcpath)+('/x'*srcdepth_extra)
up_src=len(os.path.relpath(srcdir,R).split('/'))
up_dst=len(os.path.relpath(os.path.dirname(dst),R).split('/'))
open(tmp,'w').write(text)
subprocess.run(['python3',T+'/port.py',tmp,dst],check=True)
s=open(dst).read()
def fix(m):
    ups=m.group(2).count("../")-1; target_up=ups-up_src+up_dst
    return m.group(1)+'"'+'../'*target_up
s=re.sub(r'(include(?:_str|_bytes)?!\(\s*)"((?:\.\./)+)',fix,s)
open(dst,'w').write(s)
s=open(decl).read()
if not re.search(r'^mod '+leaf+';',s,re.M):
    open(decl,'a').write('mod '+leaf+';\n')
subprocess.run(['python3',T+'/tidy.py',dst])
print(dst)
