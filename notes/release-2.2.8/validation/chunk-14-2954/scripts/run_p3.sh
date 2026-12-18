#!/bin/bash
D=/home/user/audit/notes/release-2.2.8/validation/chunk-14-2954
for b in rc rc5; do timeout 120 /home/user/$b/target/debug/tcl diag --dialect tcl8.6 --json $D/fixtures/p3/*.tcl > $D/raw/p3_${b}_8.6.json; done
