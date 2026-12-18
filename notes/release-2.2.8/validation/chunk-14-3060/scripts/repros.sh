#!/usr/bin/env bash
# Run each repro: CLI (1-based) on fixed+base for tcl8.6/9.0, tclsh oracle. Output to stdout.
cd "$(dirname "$0")/../repros"
B=/tmp/claude-0/s/252694261972/scratchpad/v3060/bin
export TCLLIBPATH=/home/user/tcl-lsp/tmp/tcllib-2.0/modules
for f in p*.tcl; do
  echo "=== $f"; cat -n $f
  for b in fixed base; do for d in tcl8.6 tcl9.0; do
    echo "--- $b $d (CLI, 1-based line:col)"; $B/$b/tcl diag --dialect $d $f 2>&1 | sed "s|^.*/$f:||" | cut -c1-200
  done; done
  for v in 8.6 9.0; do echo "--- tclsh$v"; (cd /tmp && ~/.local/bin/tclsh$v $OLDPWD/$f 2>&1 | grep -v "error reading package index" | head -3; echo "exit=${PIPESTATUS[0]}"); done
done
