#!/usr/bin/env bash
# usage: replay.sh <bindir> <outdir> fixture.tcl...
set -u
bin=$1; out=$2; shift 2
mkdir -p "$out"
total=0; changed=0
for f in "$@"; do
  name=$(basename "$f" .tcl)
  for r in 8.4 8.5 8.6 9.0 9.1; do
    for prof in readability standard full aggressive default; do
      w="$out/$name-$r-$prof"; mkdir -p "$w"
      cp "$f" "$w/orig.tcl"
      if [[ $prof == default ]]; then "$bin/tcl" opt --dialect "tcl$r" "$f" > "$w/opt.raw"; else "$bin/tcl" opt --profile "$prof" --dialect "tcl$r" "$f" > "$w/opt.raw"; fi
      grep -v '^#' "$w/opt.raw" > "$w/opt.tcl"
      for v in orig opt; do
        (cd "$w" && "tclsh$r" $v.tcl > $v.out 2> $v.err; echo $? > $v.rc
         printf 'puts [list [catch {source %s.tcl} result] $result]\n' $v > $v.res.tcl
         "tclsh$r" $v.res.tcl > $v.res 2>&1)
      done
      total=$((total+1))
      # Tcl's error trace names the script: compare with opt.tcl read as orig.tcl.
      for k in err res; do sed 's/"opt\.tcl"/"orig.tcl"/g; s/opt\.tcl/orig.tcl/g' "$w/opt.$k" > "$w/opt.$k.norm"; done
      if ! (cd "$w" && cmp -s orig.out opt.out && cmp -s orig.err opt.err.norm && cmp -s orig.rc opt.rc && cmp -s orig.res opt.res.norm); then
        changed=$((changed+1)); echo "CHANGED $name $r $prof"
      fi
      rw=$(grep -cE '^# O[0-9]+' "$w/opt.raw")
      echo "$name $r $prof rewrites=$rw rc=$(cat $w/orig.rc)/$(cat $w/opt.rc) out=$(tr '\n' '|' < $w/orig.out)/$(tr '\n' '|' < $w/opt.out)" >> "$out/summary.txt"
    done
  done
done
echo "total=$total changed=$changed"
