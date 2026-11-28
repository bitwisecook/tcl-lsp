#!/usr/bin/env python3
"""doclinks.py REMOVED_LIST MOVED_MAP : in docs/**/*.md, for proof bullets linking a tcl-vm file and naming a
removed test: repoint to the moved file (MOVED_MAP lines 'testname<TAB>new/path.rs') or delete the bullet."""
import sys,re,glob
removed=set(l.strip().split('::')[-1] for l in open(sys.argv[1]) if l.strip())
moved=dict(l.rstrip('\n').split('\t') for l in open(sys.argv[2]) if l.strip())
pat=re.compile(r'^- \[(rust/tcl-vm/src/[^\]]+)\]\((?:\.\./)+(rust/tcl-vm/src/[^)]+)\), `([^`]+)`')
for f in glob.glob('/home/user/tcl-lsp/docs/**/*.md',recursive=True):
    lines=open(f).read().split('\n'); out=[]; changed=False
    for l in lines:
        m=pat.match(l)
        if m:
            name=m.group(3).split('::')[-1]
            if name in removed:
                changed=True
                if name in moved:
                    new=moved[name]; l=l.replace(m.group(1),new,1).replace(m.group(2),new,1)
                else:
                    continue
        out.append(l)
    if changed:
        open(f,'w').write('\n'.join(out)); print(f)
