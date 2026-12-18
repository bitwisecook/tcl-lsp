#!/bin/bash
# Part 1 LSP replay on corpus files; B=base|fixed
K=/tmp/claude-0/s/252694261972/scratchpad/keep
S=$(dirname $0)/lspq.py
R=$(dirname $0)/../raw
b=$1
run() { # name dir file pos
  timeout 420 python3 $S $K/$b-3078/tcl-lsp-server fixtures/p1/$2/$3 --pos $4 --timeout 170 > $R/p1-$b-$2.json 2>$R/p1-$b-$2.err; echo "$b $2 rc=$?"; }
run httpd httpd httpd.tcl 773:9,1011:66,1014:64
run cat cat cat.tcl 72:51,126:11,127:50
run tool tool tool.tcl 1284:17,1298:15,1314:9
run practcl practcl practcl.tcl 3747:9,3874:43
