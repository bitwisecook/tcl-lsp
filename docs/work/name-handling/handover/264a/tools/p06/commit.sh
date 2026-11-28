#!/bin/bash
# usage: commit.sh MSGFILE   env: ROWDELTA (tests to subtract from the tcl-compiler row), P06NOTE (e.g. "167 of 533 so far"),
#   CBRS=1 to take rust/tcl-compiler/src/command_binding.rs from cbrs.new, EXTRA="src=dst ..." extra files
set -e
cd /home/user/tcl-lsp
S=/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p06
git fetch -q origin
export GIT_INDEX_FILE=$(mktemp)
git read-tree origin/work
PATHS="rust/tcl-compiler-it/tests/it_3/unit_p06 rust/tcl-compiler/src/command_binding/logical_purpose_tests.rs"
for m in $(cat $S/mods.txt); do
  for p in rust/tcl-compiler/src/$m.rs rust/tcl-compiler/src/$m; do
    if [ -e $p ] || git cat-file -e origin/work:$p 2>/dev/null; then PATHS="$PATHS $p"; fi
  done
done
git add -A -- $PATHS
L=docs/work/name-handling/ownership/registry-test-moves.tsv
git show origin/work:$L > $S/ledger.cur
python3 - "$S/ledger.cur" "$ROWDELTA" "$P06NOTE" <<'PY'
import sys,re
p,d=sys.argv[1],int(sys.argv[2])
lines=open(p).read().split('\n')
for i,l in enumerate(lines):
    f=l.split('\t')
    if len(f)>3 and f[0]=='tcl-compiler' and f[1]=='lib':
        f[2]=str(int(f[2])-d)
        note=f[3]
        mine='P06 (%s)' % sys.argv[3]
        if re.search(r'P06 \([^)]*\)',note):
            note=re.sub(r'P06 \([^)]*\)',mine,note)
        else:
            note=note.replace('; per-module',', '+mine+'; per-module',1)
        f[3]=note
        lines[i]='\t'.join(f)
        print('row',f[2], note)
open(p,'w').write('\n'.join(lines))
PY
H=$(git hash-object -w $S/ledger.cur); git update-index --cacheinfo 100644,$H,$L
if [ -n "$CBRS" ]; then H=$(git hash-object -w $S/cbrs.new); git update-index --cacheinfo 100644,$H,rust/tcl-compiler/src/command_binding.rs; fi
for pair in $EXTRA; do src=${pair%%=*}; dst=${pair#*=}; H=$(git hash-object -w $src); git update-index --add --cacheinfo 100644,$H,$dst; done
T=$(git write-tree)
git diff --cached --stat origin/work | tail -3
C=$(git commit-tree $T -p origin/work -F "$1")
echo commit $C
if [ -z "$DRY" ]; then git push origin $C:refs/heads/work; fi
rm -f $GIT_INDEX_FILE
