#!/bin/bash
S=/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p06
cd $S
for i in $(seq 1 ${1:-25}); do
  ./chkpend.sh
  r=$(tail -1 p.err)
  echo "round $i $r" 
  [ "$r" = "done 0" ] && break
  python3 autotrim2.py p.json
done
