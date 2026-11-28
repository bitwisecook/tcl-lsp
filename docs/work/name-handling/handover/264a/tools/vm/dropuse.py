#!/usr/bin/env python3
"""dropuse.py BUILD : delete `use` statements (whole statement) reported as unresolved/private at their locations."""
import re,sys,collections
out=open(sys.argv[1]).read().splitlines()
hits=collections.defaultdict(set); cur=None
for l in out:
    if l.startswith('error'): cur=l
    m=re.match(r'\s*--> (rust/tcl-vm-it/[^:]+):(\d+):',l)
    if m and cur and ('E0432' in cur or 'E0603' in cur):
        hits[m.group(1)].add(int(m.group(2))); cur=None
    elif m: cur=None
for f,lines in hits.items():
    p='/home/user/tcl-lsp/'+f; src=open(p).read().split('\n')
    kill=set()
    for ln in lines:
        i=ln-1
        # walk back to statement start
        while i>0 and not re.match(r'\s*(pub )?use ',src[i]): i-=1
        j=i
        while not src[j].rstrip().endswith(';'): j+=1
        kill.update(range(i,j+1))
    src=[l for k,l in enumerate(src) if k not in kill]
    open(p,'w').write('\n'.join(src)); print('dropped',len(kill),'lines in',f)
