#!/usr/bin/env bash
# usage: run_c2_c140_c180.sh <worktree> <outdir>
set -u
WT=$1; OUT=$2; N=/home/user/audit/notes
mkdir -p "$OUT"; cd "$WT"
P="python3 .claude/skills/tcl-probe/tcl_probe.py"
git rev-parse HEAD > "$OUT/sha.txt"
$P diag --require-fresh --show-suppressed $N/2555/exact.tcl > "$OUT/c2-exact-cli.txt" 2>&1
$P diag --require-fresh --show-suppressed $N/2555/tcl84.tcl > "$OUT/c2-tcl84-cli.txt" 2>&1
for d in tcl8.4 tcl8.5 tcl8.6 tcl9.0 tcl9.1; do
  $P diag --require-fresh --show-suppressed --dialect $d $N/2555/exact.tcl > "$OUT/c2-exact-$d.txt" 2>&1
done
$P lsp --require-fresh --settle diagnostics $N/2555/exact.tcl > "$OUT/c2-exact-lsp.txt" 2>&1
$P lsp --require-fresh --settle diagnostics $N/2555/tcl84.tcl > "$OUT/c2-tcl84-lsp.txt" 2>&1
for f in c140/sub.tcl c140/top.tcl c140/hooks.tcl c180/hooks.tcl; do
  b=$(echo $f | tr / -)
  $P diag --require-fresh --show-suppressed --code W105 --code W101 --code W301 $N/$f > "$OUT/$b-cli.txt" 2>&1
  $P lsp --require-fresh --settle diagnostics $N/$f > "$OUT/$b-lsp.txt" 2>&1
done
echo done
