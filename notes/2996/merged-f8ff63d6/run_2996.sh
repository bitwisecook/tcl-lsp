#!/usr/bin/env bash
# usage: run_2996.sh <worktree> <outdir>   (needs the worktree's fresh debug build)
set -u
export LC_ALL=C.UTF-8
WT=$1; OUT=$2; W=/tmp/claude-0/s/312099748363/scratchpad/2996
mkdir -p "$OUT"; cd "$WT"; T=$WT/target/debug/tcl
git rev-parse HEAD > "$OUT/sha.txt"
python3 .claude/skills/tcl-probe/tcl_probe.py diag --require-fresh $W/m1.tcl > "$OUT/fresh.txt" 2>&1
# optimiser witnesses: tclsh(original) vs tclsh(tcl opt output), per release
for f in m1 m2 m3 o1 o2 o3 k k3; do
  for v in 8.4 8.5 8.6 9.0 9.1; do
    o=$(tclsh$v $W/$f.tcl 2>&1); e=$?
    $T opt --dialect tcl$v $W/$f.tcl > "$OUT/$f.opt$v.tcl" 2>"$OUT/$f.opt$v.err"
    codes=$(grep -oE 'O[0-9]{3}' "$OUT/$f.opt$v.tcl" "$OUT/$f.opt$v.err" | sed 's/.*://' | sort -u | tr '\n' ' ')
    o2=$(tclsh$v "$OUT/$f.opt$v.tcl" 2>&1); e2=$?; o2=$(echo "$o2" | sed "s#$OUT/$f.opt$v.tcl#$W/$f.tcl#g")
    [ "$o/$e" = "$o2/$e2" ] && r=MATCH || r=DIFF
    printf '%s %s %s | orig=%s/%s opt=%s/%s | %s\n' $f $v $r "$(echo "$o"|head -1)" $e "$(echo "$o2"|head -1)" $e2 "$codes"
  done
done > "$OUT/opt-witnesses.txt"
# minify witnesses (C23, C135)
for f in c23 c23s c135; do
  for v in 8.4 8.5 8.6 9.0 9.1; do
    o=$(tclsh$v $W/$f.tcl 2>&1); e=$?
    $T minify --compact --dialect tcl$v $W/$f.tcl > "$OUT/$f.min$v.tcl" 2>&1
    o2=$(tclsh$v "$OUT/$f.min$v.tcl" 2>&1); e2=$?
    [ "$o/$e" = "$o2/$e2" ] && r=MATCH || r=DIFF
    printf '%s %s %s | orig=%s/%s min=%s/%s\n' $f $v $r "$(echo "$o"|head -1)" $e "$(echo "$o2"|head -1)" $e2
  done
done > "$OUT/minify-witnesses.txt"
# C136 expr lexer witnesses: diag per release
for f in c136a c136b c136c c136d; do
  python3 .claude/skills/tcl-probe/tcl_probe.py diag --require-fresh --oracle --dialect tcl8.4 --dialect tcl8.6 --dialect tcl9.1 $W/$f.tcl > "$OUT/$f-diag.txt" 2>&1
done
# C23 LSP rename on 8.4
python3 .claude/skills/tcl-probe/tcl_probe.py lsp --require-fresh --settle --language-id tcl8.4 --new-name z rename $W/c23.tcl 0 32 > "$OUT/c23-rename-probe.txt" 2>&1 || true
grep -c MATCH "$OUT/opt-witnesses.txt" "$OUT/minify-witnesses.txt"; grep DIFF "$OUT/opt-witnesses.txt" "$OUT/minify-witnesses.txt"
echo done
