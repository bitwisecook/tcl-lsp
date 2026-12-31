#!/bin/bash
# act12.sh TAG OUTDIR: code actions (Extract, Inline and all others) applied through the server and run in tclsh
S=/home/user/bin/tcl-lsp-server-$1; O=$2; mkdir -p $O; cd /mnt/project-files/release-2.2.8/wact
for V in 8.6 9.0; do J=2 python3 ext.py $S $V > $O/ext-$V.txt 2>&1; echo "== ext $V $(grep 'programs {' $O/ext-$V.txt)"; done
J=2 python3 op.py $S 8.6 > $O/op.txt 2>&1; echo "== op $(grep 'programs {' $O/op.txt)"
for q in "1 8.6" "2 9.0" "3 8.6"; do set -- $q; SEED=$1 N=43 J=2 python3 gen.py $S $2 > $O/act-$1.txt 2>&1; echo "== act $1 $(grep 'programs {' $O/act-$1.txt)"; done; echo ALLDONE
