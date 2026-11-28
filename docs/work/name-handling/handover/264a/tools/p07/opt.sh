#!/bin/bash
# opt.sh DIALECT SOURCE  -> optimisation codes and rewritten text
export TCL_REGISTRY_TEST_INSTALL=1
d=$1; shift
for s in "$@"; do echo "--- $s"; /home/user/tcl-lsp/target/debug/tcl opt --dialect $d --source "$s" 2>/dev/null | grep -v '^# ---\|^$'; done
