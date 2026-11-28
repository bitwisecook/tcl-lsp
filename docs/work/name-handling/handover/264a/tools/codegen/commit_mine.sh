#!/bin/bash
# usage: commit_mine.sh MSGFILE -- paths...   (whole files)
# Shared docs (plan.md, registry-test-moves.tsv) take only my line from the
# working tree onto HEAD's version.
set -e
cd /home/user/tcl-lsp
MSG=$1; shift; [ "$1" = "--" ] && shift
export GIT_INDEX_FILE=$(mktemp -u /tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/cg/idx.XXXX)
git read-tree HEAD
for p in "$@"; do
  if [ -e "$p" ]; then git add -A -- "$p"; else git rm -q -r --cached --ignore-unmatch -- "$p"; fi
done
T=/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/cg
python3 - <<'PY'
import subprocess
def head(p): return subprocess.run(['git','show','HEAD:'+p],capture_output=True,text=True,check=True).stdout
def mine(p, pred):
    h=head(p).split('\n'); w=open(p).read().split('\n')
    wl=[l for l in w if pred(l)]; assert len(wl)==1, (p, len(wl))
    idx=[i for i,l in enumerate(h) if pred(l)]
    if idx: h[idx[0]]=wl[0]
    else:
        raise SystemExit('my line not in HEAD for '+p)
    return '\n'.join(h)
out={}
out['docs/work/name-handling/ownership/registry-test-moves.tsv']=mine('docs/work/name-handling/ownership/registry-test-moves.tsv', lambda l:l.startswith('tcl-codegen\tlib\t'))
out['docs/work/name-handling/plan.md']=mine('docs/work/name-handling/plan.md', lambda l:'(`tcl-codegen`, to `tcl-codegen-it` `it_3`)' in l)
for p,c in out.items():
    b=subprocess.run(['git','hash-object','-w','--stdin'],input=c,capture_output=True,text=True,check=True).stdout.strip()
    subprocess.run(['git','update-index','--cacheinfo','100644,%s,%s'%(b,p)],check=True)
PY
TREE=$(git write-tree)
C=$(git commit-tree $TREE -p HEAD -F $MSG)
git update-ref refs/heads/work $C HEAD
rm -f $GIT_INDEX_FILE
unset GIT_INDEX_FILE
git reset -q -- "$@" docs/work/name-handling/ownership/registry-test-moves.tsv docs/work/name-handling/plan.md
git log --oneline -1
