#!/bin/bash
# usage: run_cli_p2.sh rc|rc5 ; all 5 dialects, CPU time recorded
D=/home/user/audit/notes/release-2.2.8/validation/chunk-14-2954
b=$1
for v in 8.4 8.5 8.6 9.0 9.1; do
  ( time timeout 1500 /home/user/$b/target/debug/tcl diag --dialect tcl$v --json $D/fixtures/p2/*.tcl > $D/raw/p2_${b}_$v.json 2>$D/raw/p2_${b}_$v.err ) 2> $D/raw/p2_${b}_$v.time
done
