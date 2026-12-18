#!/bin/bash
K=/tmp/claude-0/s/252694261972/scratchpad/keep
cd $(dirname $0)/..
b=$1
S=scripts/lspq.py; R=raw
run() { s=$(date +%s); timeout 1500 python3 $S $K/$b-3078/tcl-lsp-server fixtures/p1/$1/$2 --pos $3 --timeout 900 > $R/p1b-$b-$1.json 2>$R/p1b-$b-$1.err; echo "$b $1 rc=$? secs=$(( $(date +%s)-s ))"; }
[ "$b" = fixed ] && run tool tool.tcl 1284:17,1298:15,1314:9
run practcl90 practcl.tcl 3747:9,3874:43
