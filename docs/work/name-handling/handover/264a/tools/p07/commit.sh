#!/bin/bash
# usage: commit.sh MSGFILE   env: TOTAL = P07 tests moved/rewritten/deleted so far (cumulative), PREV = cumulative already in origin's row
set -e
cd /home/user/tcl-lsp
S=/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p07
git fetch -q origin
P="rust/tcl-compiler/src/optimiser rust/tcl-compiler/src/registry_invocation rust/tcl-compiler/src/registry_invocation.rs rust/tcl-compiler-it/tests/it_4/unit_p07"
if [ -n "$(git diff 0dd1893 origin/work --stat -- rust/tcl-compiler/src/optimiser rust/tcl-compiler/src/registry_invocation rust/tcl-compiler/src/registry_invocation.rs rust/tcl-compiler-it/tests/it_4/unit_p07 | grep -v unit_p07)" ]; then echo "origin changed my src paths"; git diff 0dd1893 origin/work --stat -- $P; exit 1; fi
export GIT_INDEX_FILE=$(mktemp)
git read-tree origin/work
git add -A -- $P
L=docs/work/name-handling/ownership/registry-test-moves.tsv
git show origin/work:$L > $S/ledger.cur
python3 - "$S/ledger.cur" "$TOTAL" "$NOTE" <<'PY'
import sys,re
p,total,note=sys.argv[1],int(sys.argv[2]),sys.argv[3]
lines=open(p).read().split('\n')
for i,l in enumerate(lines):
    f=l.split('\t')
    if len(f)>3 and f[0]=='tcl-compiler' and f[1]=='lib':
        m=re.search(r'P07 \((\d+)[^)]*\)',f[3])
        prev=int(m.group(1)) if m else 0
        f[2]=str(int(f[2])-(total-prev))
        mine='P07 (%s)'%note
        if m: f[3]=re.sub(r'P07 \([^)]*\)',mine,f[3])
        else: f[3]=f[3].replace('; per-module',', '+mine+'; per-module',1)
        lines[i]='\t'.join(f); print('row',f[2],'delta',total-prev)
open(p,'w').write('\n'.join(lines))
PY
H=$(git hash-object -w $S/ledger.cur); git update-index --cacheinfo 100644,$H,$L
for pair in $EXTRA; do src=${pair%%=*}; dst=${pair#*=}; H=$(git hash-object -w $src); git update-index --add --cacheinfo 100644,$H,$dst; done
T=$(git write-tree)
C=$(git commit-tree $T -p origin/work -F "$1")
echo commit $C
git diff --stat origin/work $C | tail -3
git push origin $C:refs/heads/work
rm -f $GIT_INDEX_FILE
