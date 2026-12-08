#!/usr/bin/env bash
# matrix3.sh — standalone base/fix3 and WASM base/fix3 against C for every #2311 script, line diffs included.
set -u
N=/home/user/tracker/notes/2311/group11; H=$N/harness; S=/tmp/claude-0/s/453848410557/scratchpad
for script in $N/2311.tcl $N/2311-controls.tcl $N/fallback0.tcl $N/upvar_frame_scope.tcl $N/review/*.tcl; do
  name=$(basename $script .tcl); out=$N/out3-$name
  echo "## $name"
  $H/oracle.sh $out $script
  for tag in base-79857da2 2311-fix3; do
    short=${tag%%-*}; [ $tag = 2311-fix3 ] && short=fix3
    $H/standalone.sh $out $script sa-$short $S/run_script-$tag
    $H/compare.sh $out sa-$short
  done
  $H/wasm_compare.sh $out $script wasm-base $S/tcl_runtime-engine-base-79857da2.wasm 2>/dev/null
  $H/wasm_compare.sh $out $script wasm-fix3 $S/tcl_runtime-engine-2311-fix3.wasm 2>/dev/null
  for r in 8.4 8.5 8.6 9.0 9.1; do
    if ! cmp -s $out/c-$r.stdout $out/sa-fix3-$r.stdout; then
      echo "-- $r sa-fix3 stdout vs C:"; diff $out/c-$r.stdout $out/sa-fix3-$r.stdout | sed 's/^/   /'
    fi
  done
done
