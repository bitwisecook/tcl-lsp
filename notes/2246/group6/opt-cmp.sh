#!/bin/bash
# opt-cmp.sh BASEBIN NEWBIN FILE... : show opt diffs, then run original vs each rewrite on pinned Tcl
base=$1; new=$2; shift 2
for f in "$@"; do
  d=$(dirname $f); b=${f%.tcl}
  $base opt --dialect tcl8.6 $f > $b.opt-base.tcl 2>/dev/null
  $new opt --dialect tcl8.6 $f > $b.opt-new.tcl 2>/dev/null
  if cmp -s $b.opt-base.tcl $b.opt-new.tcl; then echo "== $f: opt identical"; else echo "== $f: opt DIFFERS"; diff $b.opt-base.tcl $b.opt-new.tcl | sed 's/^/    /'; fi
  for v in 8.5 8.6 9.0 9.1; do
    o=$(~/.local/bin/tclsh$v $f 2>&1; echo "exit=$?")
    for k in base new; do
      r=$(~/.local/bin/tclsh$v $b.opt-$k.tcl 2>&1; echo "exit=$?")
      [ "$o" = "$r" ] || echo "   MISMATCH $v opt-$k: orig=[$(echo "$o"|tr '\n' '|')] opt=[$(echo "$r"|tr '\n' '|')]"
    done
  done
done
