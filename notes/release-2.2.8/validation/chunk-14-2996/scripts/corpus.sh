#!/usr/bin/env bash
cd /home/user/audit/notes/release-2.2.8/validation/chunk-14-2996/corpus; export LC_ALL=C.UTF-8
for d in 8.6 8.4; do for b in fixed base; do
  case $b in fixed) T=/home/user/rc4/target/debug/tcl;; base) T=/home/user/rc3/target/debug/tcl;; esac
  ( s=$(date +%s); nice $T opt --dialect tcl$d $(cat files100.txt) > opt_${b}_$d.out 2> opt_${b}_$d.err; echo "$b $d rc=$? $(( $(date +%s)-s ))s" >> corpus.log ) &
done; done; wait; echo ALLDONE >> corpus.log
