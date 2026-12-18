#!/bin/bash
# tclsh truth (all 5) + CLI base/fixed (8.6 and 8.4/9.1 where relevant) for each repro
cd "$(dirname "$0")"
for f in R*.tcl; do
  echo "=== $f"; sed 's/^/    | /' $f
  for v in 8.4 8.5 8.6 9.0 9.1; do printf 'tclsh%s: ' $v; ~/.local/bin/tclsh$v ../scripts/oracle_driver.tcl $f 2>&1 </dev/null | grep -a ^RESULT; done
  for v in 8.4 8.6 9.1; do for b in rc rc5; do printf '%s tcl%s: ' $([ $b = rc ] && echo base || echo fixed) $v; /home/user/$b/target/debug/tcl diag --dialect tcl$v $f 2>&1 | grep -a "W23" | sed 's|.*repros/||;s/  */ /g' || true; echo; done; done
done
