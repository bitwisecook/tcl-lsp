#!/usr/bin/env bash
# wasm_compare.sh OUTDIR SCRIPT TAG RUNTIME_WASM [releases...] — WASM product vs C (stdout up to options).
set -u
out=$1; script=$2; tag=$3; rt=$4; shift 4
releases=("$@"); [ ${#releases[@]} -eq 0 ] && releases=(8.4 8.5 8.6 9.0 9.1)
B=/tmp/claude-0/s/453848410557/scratchpad/bin
declare -A full=([8.4]=8.4.20 [8.5]=8.5.19 [8.6]=8.6.18 [9.0]=9.0.5 [9.1]=9.1.0)
mkdir -p "$out"; rc=0
for r in "${releases[@]}"; do
  env -u TCL_LIBRARY TCL_LIBRARY=/home/user/tcl-lsp/tmp/tcl${full[$r]}/library LC_ALL=C.UTF-8 /home/user/tcl-lsp/tmp/tcl${full[$r]}/unix/tclsh $B/c_wasm_like.tcl "$script" >"$out/cw-$r.stdout" 2>"$out/cw-$r.stderr"
  python3 $B/wasm_run.py /home/user/tcl-lsp/target/debug/tcl "$rt" "$script" "$r" "$out/$tag-$r"
  if [ "$(cat $out/$tag-$r.plan 2>/dev/null)" = void ]; then
    ref="$out/c-$r.stdout"; cp "$out/$tag-$r.stdout" "$out/$tag-$r.report"; kind=stdout
  else
    ref="$out/cw-$r.stdout"; sed '/^--- options$/,$d' "$out/$tag-$r.stdout" > "$out/$tag-$r.report"; kind=report
  fi
  if cmp -s "$ref" "$out/$tag-$r.report" && [ "$(cat $out/$tag-$r.status)" = 0 ]; then echo "$r $tag: $kind=same"; else echo "$r $tag: $kind=DIFF status=$(cat $out/$tag-$r.status)"; rc=1; fi
done
exit $rc
