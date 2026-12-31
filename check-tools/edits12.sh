#!/bin/bash
# edits12.sh TAG OUTDIR: Extract in loops and Inline between namespaces, applied and run (wact/pr12.py)
export PATH=/tmp/steward/bin:$PATH; S=/home/user/bin/tcl-lsp-server-$1; O=$2; cd /mnt/project-files/release-2.2.8/wact
for q in "loop 8.6 200 11" "ns 8.6 250 12" "loop 9.0 100 13" "ns 9.0 120 14"; do set -- $q; KIND=$1 N=$3 SEED=$4 J=3 python3 pr12.py $S $2 > $O/edits-$1-$2.txt 2>&1; echo "$(grep ' programs {' $O/edits-$1-$2.txt)"; done; echo EDITSDONE
