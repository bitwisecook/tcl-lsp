#!/usr/bin/env bash
set -euo pipefail
audit_out=/tmp/tcl-since-225/2213
audit_refs=/tmp/tcl-since-225/2189/review/ref-bin-9.0.5
audit_target=${1:?fresh isolated Cargo target directory}
audit_fixture="$audit_out/parity-fresh-interpreter.tcl"
mkdir -p "$audit_out/merged-matrix"
for audit_release in 8.6 9.0; do
    audit_c="$audit_out/merged-matrix/c-$audit_release"
    "$audit_refs/tclsh$audit_release" "$audit_fixture" > "$audit_c.stdout" 2> "$audit_c.stderr"
    for audit_runtime in vm standalone; do
        audit_path="$audit_out/merged-matrix/$audit_runtime-$audit_release"
        case "$audit_runtime" in
            vm) audit_run=("$audit_target/debug/tclvm") ;;
            standalone) audit_run=("$audit_target/debug/examples/run_script" --quiet) ;;
        esac
        audit_status=0
        "${audit_run[@]}" --tcl-version "$audit_release" "$audit_fixture" > "$audit_path.stdout" 2> "$audit_path.stderr" || audit_status=$?
        printf '%s\n' "$audit_status" > "$audit_path.status"
        test "$audit_status" = 0
        cmp "$audit_c.stdout" "$audit_path.stdout"
        cmp "$audit_c.stderr" "$audit_path.stderr"
        printf '%s %s: %s exact cases match Tcl, exit %s\n' "$audit_runtime" "$audit_release" "$(wc -l < "$audit_path.stdout")" "$audit_status"
    done
done
