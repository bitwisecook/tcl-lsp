#!/usr/bin/env bash
# tclvm.sh OUTDIR SCRIPT TAG BIN [releases...] — run tclvm --tcl-version per release.
set -u
out=$1; script=$2; tag=$3; bin=$4; shift 4
releases=("$@"); [ ${#releases[@]} -eq 0 ] && releases=(8.4 8.5 8.6 9.0 9.1)
mkdir -p "$out"
for r in "${releases[@]}"; do
  st=0
  env -u TCL_LIBRARY LC_ALL=C.UTF-8 "$bin" --tcl-version "$r" "$script" >"$out/$tag-$r.stdout" 2>"$out/$tag-$r.stderr" </dev/null || st=$?
  echo $st >"$out/$tag-$r.status"
done
