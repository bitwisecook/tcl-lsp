#!/usr/bin/env bash
# Replay chunk 14's witnesses (read-only source dir) on a given binary.  usage: part1_replay.sh <fixed|base>
set -u
export LC_ALL=C.UTF-8
B=$1
case $B in fixed) T=/home/user/rc4/target/debug/tcl;; base) T=/home/user/rc3/target/debug/tcl;; esac
W=/home/user/audit/notes/2996/merged-f8ff63d6/witnesses
R=$(cd "$(dirname "$0")/.." && pwd)/part1/$B
mkdir -p $R
run1() { f=$1; v=$2
  o=$(tclsh$v $W/$f.tcl 2>&1); e=$?
  $T opt --dialect tcl$v $W/$f.tcl > "$R/$f.opt$v.tcl" 2>"$R/$f.opt$v.err"
  codes=$(grep -oE '# O[0-9]{3}' "$R/$f.opt$v.tcl" | sed 's/# //' | sort -u | tr '\n' ' ')
  o2=$(tclsh$v "$R/$f.opt$v.tcl" 2>&1); e2=$?; o2=$(echo "$o2" | sed "s#$R/$f.opt$v.tcl#$W/$f.tcl#g")
  [ "$o/$e" = "$o2/$e2" ] && r=MATCH || r=DIFF
  printf '%s %s %s | orig=%s/%s opt=%s/%s | %s\n' $f $v $r "$(echo "$o"|head -1)" $e "$(echo "$o2"|head -1)" $e2 "$codes"
}
for f in m1 m2 m3 o1 o2 o3 k k3; do for v in 8.4 8.5 8.6 9.0 9.1; do run1 $f $v & done; wait; done | sort > $R/opt-witnesses.txt
for f in c23 c23s c135; do for v in 8.4 8.5 8.6 9.0 9.1; do (
    o=$(tclsh$v $W/$f.tcl 2>&1); e=$?
    $T minify --compact --dialect tcl$v $W/$f.tcl > "$R/$f.min$v.tcl" 2>&1
    o2=$(tclsh$v "$R/$f.min$v.tcl" 2>&1); e2=$?
    [ "$o/$e" = "$o2/$e2" ] && r=MATCH || r=DIFF
    printf '%s %s %s | orig=%s/%s min=%s/%s\n' $f $v $r "$(echo "$o"|head -1)" $e "$(echo "$o2"|head -1)" $e2 ) & done; wait; done | sort > $R/minify-witnesses.txt
# C136 diag: fixed binary, tcl diag per dialect
for f in c136a c136b c136c c136d; do for v in 8.4 8.6 9.1; do
  echo "== $f tcl$v"; $T diag --dialect tcl$v $W/$f.tcl 2>&1 | sed 's#/home/user/audit[^ ]*/##' ; done; done > $R/c136-diag.txt 2>&1
echo done
