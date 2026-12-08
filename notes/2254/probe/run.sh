#!/bin/bash
# usage: run.sh <repo-root>
root=$1; d=/tmp/claude-0/s/989418990118/scratchpad/2254
cd "$root"
while IFS='|' read -r file at; do
  echo "### $file --at '$at'"
  python3 .claude/skills/tcl-probe/tcl_probe.py lsp hover --require-fresh --server-bin "$root/target/debug/tcl-lsp-server" --at "$at" "$d/$file" 2>&1 | grep -v '^\s*$' | head -14
  echo "exit=${PIPESTATUS[0]}"
done <<'CASES'
clock.tcl|%Y
clock_cont.tcl|%H
format.tcl|%d
format_qual.tcl|%5
scan.tcl|%d
regexp_qual.tcl|^(\w
binary.tcl|cI
binary.tcl|a4
regsub.tcl|\1
control_puts.tcl|%Y
CASES
