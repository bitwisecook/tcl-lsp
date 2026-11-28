"""In a merge with conflicts in the shared docs: take origin's file and put
my tcl-codegen line from our side onto it."""
import subprocess
def show(ref, p): return subprocess.run(['git','show',f'{ref}:{p}'],capture_output=True,text=True,check=True).stdout
for p, pred in [
    ('docs/work/name-handling/ownership/registry-test-moves.tsv', lambda l: l.startswith('tcl-codegen\tlib\t')),
    ('docs/work/name-handling/plan.md', lambda l: '(`tcl-codegen`, to `tcl-codegen-it` `it_3`)' in l),
]:
    ours=[l for l in show('HEAD',p).split('\n') if pred(l)]
    theirs=show('MERGE_HEAD',p).split('\n')
    assert len(ours)==1
    idx=[i for i,l in enumerate(theirs) if pred(l)]
    if idx: theirs[idx[0]]=ours[0]
    else: raise SystemExit('no line in theirs: '+p)
    open(p,'w').write('\n'.join(theirs))
    subprocess.run(['git','add',p],check=True)
