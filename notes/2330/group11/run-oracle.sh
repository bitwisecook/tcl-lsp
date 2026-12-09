#!/usr/bin/env bash
# run-oracle.sh OUT SCRIPT — run SCRIPT on pinned tclsh 8.4.20..9.1.0, each in a fresh directory.
set -u
mkdir -p "$1"; out=$(realpath "$1"); script=$(realpath "$2")
for p in "8.4 8.4.20" "8.5 8.5.19" "8.6 8.6.18" "9.0 9.0.5" "9.1 9.1.0"; do
  set -- $p; d=$(mktemp -d)
  (cd "$d" && env -u TCL_LIBRARY TCL_LIBRARY=/home/user/tcl-lsp/tmp/tcl$2/library LC_ALL=C.UTF-8 \
    /home/user/tcl-lsp/tmp/tcl$2/unix/tclsh "$script" >"$out/c-$1.stdout" 2>"$out/c-$1.stderr"; echo $? >"$out/c-$1.status")
  rm -rf "$d"
done
