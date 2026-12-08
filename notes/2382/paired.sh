#!/usr/bin/env bash
# usage: paired.sh orig.tcl opt.tcl [releases...]
o=$1; n=$2; shift 2
rels=${*:-"8.4 8.5 8.6 9.0 9.1"}
for v in $rels; do
  t=$HOME/.local/bin/tclsh$v
  a=$(timeout 5 $t "$o" 2>/tmp/claude-0/s/882884535534/scratchpad/e1; echo "exit=$?")
  ea=$(head -1 /tmp/claude-0/s/882884535534/scratchpad/e1)
  b=$(timeout 5 $t "$n" 2>/tmp/claude-0/s/882884535534/scratchpad/e2; echo "exit=$?")
  eb=$(head -1 /tmp/claude-0/s/882884535534/scratchpad/e2)
  if [ "$a|$ea" == "$b|$eb" ]; then s=SAME; else s=DIFF; fi
  printf '%s %s orig=[%s|%s] opt=[%s|%s]\n' "$v" "$s" "$(echo $a|tr '\n' ' ')" "$ea" "$(echo $b|tr '\n' ' ')" "$eb"
done
