#!/bin/bash
SC=/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p04
cd /home/user/tcl-lsp
for i in 1 2 3 4 5 6; do
  n=$($SC/cycle.sh)
  echo "iter $i errors $n"
  [ "$n" = "0" ] && break
  python3 $SC/fixall.py
  (cd rust/tcl-compiler-it/tests/it_5/unit_p04; for f in *.rs scope_tests/*.rs; do rustfmt --edition 2024 --config skip_children=true $f; done)
done
echo loop2-done
