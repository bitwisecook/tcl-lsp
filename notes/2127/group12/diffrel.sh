#!/bin/bash
# usage: diffrel.sh <tclvm-binary> <script.tcl> [outdir] [releases...]
# Runs script under tclvm --tcl-version R and pinned tclshR; prints per-release
# exit codes and diffs stdout/stderr. Env LIMIT_KB sets ulimit -v for both.
vm="$1"; script="$2"; out="${3:-$(mktemp -d)}"; shift 3 2>/dev/null
rels=("$@"); [ ${#rels[@]} -eq 0 ] && rels=(8.4 8.5 8.6 9.0 9.1)
mkdir -p "$out"; base=$(basename "$script" .tcl)
declare -A ORACLE=([8.4]=tclsh8.4 [8.5]=tclsh8.5 [8.6]=tclsh8.6 [9.0]=tclsh9.0 [9.1]=tclsh9.1 [9.0.4]=/home/user/oracles/inst-tcl9.0.4/bin/tclsh9.0 [9.1b0]=/home/user/oracles/inst-tcl9.1b0/bin/tclsh9.1)
for r in "${rels[@]}"; do
  vr=${r%.*}; case $r in 9.0.4) vr=9.0;; 9.1b0) vr=9.1;; 8.4|8.5|8.6|9.0|9.1) vr=$r;; esac
  ( [ -n "$LIMIT_KB" ] && ulimit -v $LIMIT_KB; ulimit -c 0; timeout ${TIMEOUT:-20} ${ORACLE[$r]} "$script" >"$out/$base-$r.ref.out" 2>"$out/$base-$r.ref.err" ); rc=$?
  ( [ -n "$LIMIT_KB" ] && ulimit -v $LIMIT_KB; ulimit -c 0; timeout ${TIMEOUT:-20} "$vm" --tcl-version $vr "$script" >"$out/$base-$r.vm.out" 2>"$out/$base-$r.vm.err" ); vc=$?
  so=$(cmp -s "$out/$base-$r.ref.out" "$out/$base-$r.vm.out" && echo same || echo DIFF)
  se=$(cmp -s "$out/$base-$r.ref.err" "$out/$base-$r.vm.err" && echo same || echo DIFF)
  printf '%s\t%s\tref=%s\tvm=%s\tstdout=%s\tstderr=%s\n' "$r" "$base" "$rc" "$vc" "$so" "$se" | tee -a "$out/status.tsv"
  if [ "$so" = DIFF ] || [ -n "$VERBOSE" ]; then diff "$out/$base-$r.ref.out" "$out/$base-$r.vm.out" | head -${DIFFLINES:-20} | sed 's/^/    out /'; fi
  if [ "$se" = DIFF ] && [ -n "$SHOWERR" ]; then diff "$out/$base-$r.ref.err" "$out/$base-$r.vm.err" | head -${DIFFLINES:-20} | sed 's/^/    err /'; fi
done
