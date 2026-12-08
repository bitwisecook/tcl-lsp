#!/usr/bin/env bash
# oracle.sh OUTDIR SCRIPT [releases...] — run SCRIPT under each pinned C Tcl, capturing stdout/stderr/status.
set -u
out=$1; script=$2; shift 2
root=/home/user/tcl-lsp/tmp
releases=("$@"); [ ${#releases[@]} -eq 0 ] && releases=(8.4.20 8.5.19 8.6.18 9.0.5 9.1.0)
mkdir -p "$out"
for r in "${releases[@]}"; do
  short=${r%.*}
  st=0
  env -u TCL_LIBRARY TCL_LIBRARY="$root/tcl$r/library" LC_ALL=C.UTF-8 "$root/tcl$r/unix/tclsh" "$script" >"$out/c-$short.stdout" 2>"$out/c-$short.stderr" </dev/null || st=$?
  echo $st >"$out/c-$short.status"
done
