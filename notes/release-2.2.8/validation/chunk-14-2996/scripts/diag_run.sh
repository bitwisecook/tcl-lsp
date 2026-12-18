#!/usr/bin/env bash
# tcl diag --json over all fixtures, fixed vs base, 8.4 and 8.6 (and 9.1)
cd "$(dirname "$0")/.."; export LC_ALL=C.UTF-8
for d in 8.4 8.6 9.1; do for b in fixed base; do
  case $b in fixed) T=/home/user/rc4/target/debug/tcl;; base) T=/home/user/rc3/target/debug/tcl;; esac
  ( s=$(date +%s); $T diag --json --dialect tcl$d fixtures/fx_*.tcl > diag/${b}_$d.json 2> diag/${b}_$d.err; echo "$b $d rc=$? $(( $(date +%s)-s ))s" >> diag/diag.log ) &
done; done; wait; echo ALLDONE >> diag/diag.log
