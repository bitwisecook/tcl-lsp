#!/bin/bash
D=/home/user/audit/notes/release-2.2.8/validation/chunk-14-2954
for v in 8.4 8.5 8.6 9.0 9.1; do
  : > $D/raw/oracle_$v.txt
  for f in $D/fixtures/p2/*.tcl; do
    r=$(timeout 20 ~/.local/bin/tclsh$v $D/scripts/oracle_driver.tcl $f 2>&1 </dev/null | grep -a '^RESULT' | tail -1)
    [ -z "$r" ] && r="RESULT TIMEOUT_OR_NONE"
    echo "$(basename $f .tcl) $r" >> $D/raw/oracle_$v.txt
  done
done
