#!/usr/bin/env python3
"""cleanup_merge.py NOW.tsv PREFIX... : update test-cleanup.tsv rows for tcl-vm modules starting with any PREFIX from NOW."""
import sys
L="docs/work/name-handling/ownership/test-cleanup.tsv"
now=sys.argv[1]; mine=tuple(sys.argv[2:])
def key(l): return l.split('\t')[1] if '\t' in l and not l.startswith('#') else None
def ismine(l):
    k=key(l); return k is not None and l.startswith('tcl-vm\t') and k.startswith(mine)
new={key(l):l for l in open(now).read().splitlines() if ismine(l)}
out=[]
for l in open(L).read().splitlines():
    if ismine(l):
        if key(l) in new: out.append(new.pop(key(l)))
        continue
    out.append(l)
if new: print("unplaced:", list(new), file=sys.stderr)
open(L,'w').write('\n'.join(out)+'\n')
