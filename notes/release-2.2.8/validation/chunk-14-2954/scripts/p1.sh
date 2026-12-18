#!/bin/bash
# Part 1: CLI on 5 dialects x 2 binaries, JSON
D=/home/user/audit/notes/release-2.2.8/validation/chunk-14-2954
for b in rc rc5; do for v in 8.4 8.5 8.6 9.0 9.1; do
  ( time timeout 120 /home/user/$b/target/debug/tcl diag --dialect tcl$v --json $D/fixtures/p1/*.tcl > $D/raw/p1_${b}_$v.json 2>/dev/null ) 2> $D/raw/p1_${b}_$v.time
done; done
