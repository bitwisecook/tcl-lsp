#!/bin/bash
# diff.sh BIN: each script on each release, C tclsh vs tclvm and standalone; prints line diff counts
B=$1; O=/tmp/bench/out/$(basename $B); mkdir -p $O; cd /tmp/bench/d; export TCL_LSP=/home/user/tcl-lsp
for v in 8.4 8.5 8.6 9.0 9.1; do for s in diff1 diff2 diff3 diff4 scf-load; do (
  timeout 60 tclsh$v $s.tcl >$O/$s-$v.c 2>&1
  timeout 60 $B/tclvm --tcl-version $v $s.tcl >$O/$s-$v.vm 2>&1
  timeout 60 $B/run_script --quiet --tcl-version $v $s.tcl >$O/$s-$v.rt 2>&1
  echo "$s $v lines=$(wc -l <$O/$s-$v.c) vm=$(diff $O/$s-$v.c $O/$s-$v.vm | grep -c '^[<>]') rt=$(diff $O/$s-$v.c $O/$s-$v.rt | grep -c '^[<>]')" ) & done; wait; done
