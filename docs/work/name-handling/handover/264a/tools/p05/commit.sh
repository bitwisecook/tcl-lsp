#!/bin/bash
# usage: commit.sh MSGFILE  (env ROWDELTA = tests to subtract from the tcl-compiler row; PLANFILE/CTSV optional replacement files)
set -e
cd /home/user/tcl-lsp
S=/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p05
git fetch -q origin
export GIT_INDEX_FILE=$(mktemp)
git read-tree origin/work
git add -A -- rust/tcl-compiler/src/command_binding rust/tcl-compiler/src/command_binding.rs rust/tcl-compiler-it/tests/it_2/unit_p05
# shared ledger: origin's version with our row lowered
L=docs/work/name-handling/ownership/registry-test-moves.tsv
git show origin/work:$L > $S/ledger.cur
python3 - "$S/ledger.cur" "$ROWDELTA" "$P05NOTE" <<'PY'
import sys,re
p,d=sys.argv[1],int(sys.argv[2])
lines=open(p).read().split('\n')
for i,l in enumerate(lines):
    f=l.split('\t')
    if len(f)>3 and f[0]=='tcl-compiler' and f[1]=='lib':
        f[2]=str(int(f[2])-d)
        note=f[3]
        mine='P05 (%s)' % sys.argv[3]
        if re.search(r'P05 \([^)]*\)',note):
            note=re.sub(r'P05 \([^)]*\)',mine,note)
        else:
            note=note.replace('; per-module',', '+mine+'; per-module',1)
        f[3]=note
        lines[i]='\t'.join(f)
        print('row',f[2])
open(p,'w').write('\n'.join(lines))
PY
H=$(git hash-object -w $S/ledger.cur); git update-index --cacheinfo 100644,$H,$L
for pair in $EXTRA; do src=${pair%%=*}; dst=${pair#*=}; H=$(git hash-object -w $src); git update-index --cacheinfo 100644,$H,$dst; done
T=$(git write-tree)
C=$(git commit-tree $T -p origin/work -F "$1")
echo commit $C
git diff --stat origin/work $C | tail -3
git push origin $C:refs/heads/work
rm -f $GIT_INDEX_FILE
