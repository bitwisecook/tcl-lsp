#!/usr/bin/env bash
# usage: run.sh TCL_BIN OUTDIR — report then replay three workspaces; print each replay's exit and diff
set -u
TCL=$1; W=$2
rm -rf "$W"; mkdir -p "$W/config" "$W/indexes" "$W/outside" "$W/deep/a/b/c/autoload" "$W/deep/a/b/c/abs" "$W/deep/a/b/c/local/lib"
export XDG_CONFIG_HOME=$W/config TCL_LSP_INDEX_CACHE_DIR=$W/indexes
printf '# Tcl autoload index file, version 2.0\nset auto_index(external_probe) [list source [file join $dir external.tcl]]\n' > "$W/outside/tclIndex"
printf 'proc external_probe {} {}\n' > "$W/outside/external.tcl"
printf 'lappend auto_path {%s}\nexternal_probe\n' "$W/outside" > "$W/deep/a/b/c/autoload/main.tcl"
printf 'source %s\nexternal_probe\n' "$W/outside/external.tcl" > "$W/deep/a/b/c/abs/main.tcl"
printf '# Tcl autoload index file, version 2.0\nset auto_index(local_probe) [list source [file join $dir local.tcl]]\n' > "$W/deep/a/b/c/local/lib/tclIndex"
printf 'proc local_probe {} {}\n' > "$W/deep/a/b/c/local/lib/local.tcl"
printf 'lappend auto_path [file join [file dirname [info script]] lib]\nlocal_probe\n' > "$W/deep/a/b/c/local/main.tcl"
for case in autoload abs local; do
  ws=$W/deep/a/b/c/$case
  ( cd "$ws" && "$TCL" report main.tcl --root . -o "$W/$case-report.md" >/dev/null 2>"$W/$case-report.err"; echo "== $case: report exit $?" )
  ( cd "$ws" && "$TCL" report --replay "$W/$case-report.md" > "$W/$case-replay.txt" 2>&1; echo "   replay exit $?" )
  grep -E '^[-+] ' "$W/$case-replay.txt" | sed 's/^/   /' | head -6
  grep -q "no differences" "$W/$case-replay.txt" && echo "   no differences"
done
