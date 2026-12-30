#!/bin/bash
# oo.sh OUTDIR TAG...: Tcl's own TclOO test files in both runtimes
O=/home/user/out/$1; shift; mkdir -p $O; cd /tmp/steward/run/oo; export TCLSRC=/home/user/tcl-lsp/tmp GROUP=25 J=3
for b in "$@"; do export TCLVM=/home/user/bin/tclvm-$b RUN_SCRIPT=/home/user/bin/run_script-$b; for x in vm rt; do timeout 1500 python3 suite.py $b-$x.json $x 8.6 9.0 9.1; done > $O/oo-suite-$b.txt 2>&1; done
