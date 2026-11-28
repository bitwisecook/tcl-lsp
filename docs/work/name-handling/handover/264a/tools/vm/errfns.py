#!/usr/bin/env python3
"""errfns.py CARGO_OUTPUT : print 'file fn' for each top-level fn containing an error location (tests/it_5 files)."""
import sys,re,collections
out=open(sys.argv[1]).read()
locs=collections.defaultdict(set); msgs=collections.defaultdict(set)
cur=None
for line in out.splitlines():
    if line.startswith('error'): cur=line
    m=re.match(r'\s*--> (rust/tcl-vm-it/[^:]+):(\d+):',line)
    if m and cur:
        locs[m.group(1)].add(int(m.group(2))); msgs[(m.group(1),int(m.group(2)))].add(cur); cur=None
for f,lines in locs.items():
    src=open('/home/user/tcl-lsp/'+f).read().split('\n')
    starts=[(i+1,re.match(r'(?:pub(?:\([^)]*\))? )?fn (\w+)',l).group(1)) for i,l in enumerate(src) if re.match(r'(?:pub(?:\([^)]*\))? )?fn \w+',l)]
    hit=collections.defaultdict(set)
    for ln in lines:
        name=None
        for s,n in starts:
            if s<=ln: name=n
        hit[name].update(msgs[(f,ln)])
    for n,ms in hit.items():
        print(f, n, '|', '; '.join(sorted(m[:90] for m in ms))[:300])
