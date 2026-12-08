#!/usr/bin/env bash
set -euo pipefail
audit_phase=${1:?before or after}
audit_out=/tmp/tcl-since-225/2330
audit_refs=/tmp/tcl-since-225/2189/review/ref-bin-9.0.5
audit_target=$(realpath "${2:-/workspace/tcl-lsp/target}")
export LC_ALL=C.UTF-8
unset TCL_LIBRARY
mkdir -p "$audit_out/current-$audit_phase"
audit_results="$audit_out/current-$audit_phase"
capture() {
    local name=$1
    shift
    local status=0
    "$@" > "$audit_results/$name.stdout" 2> "$audit_results/$name.stderr" || status=$?
    printf '%s\n' "$status" > "$audit_results/$name.status"
    printf '%s\t%s\t' "$name" "$status"
    od -An -tx1 -v "$audit_results/$name.stdout" | tr -d ' \n'
    printf '\n'
}
for audit_ver in 8.6 9.0; do
    for audit_case in latin1 utf8; do
        audit_script="$audit_out/outer-$audit_case-as-iso.tcl"
        capture "c-$audit_ver-$audit_case" "$audit_refs/tclsh$audit_ver" "$audit_script"
        capture "vm-$audit_ver-$audit_case" "$audit_target/debug/tclvm" --tcl-version "$audit_ver" "$audit_script"
        capture "standalone-$audit_ver-$audit_case" "$audit_target/debug/examples/run_script" --quiet --tcl-version "$audit_ver" "$audit_script"
        for audit_kind in stdout stderr status; do
            cmp "$audit_results/c-$audit_ver-$audit_case.$audit_kind" "$audit_results/vm-$audit_ver-$audit_case.$audit_kind"
            if [[ "$audit_phase" == after ]]; then
                cmp "$audit_results/c-$audit_ver-$audit_case.$audit_kind" "$audit_results/standalone-$audit_ver-$audit_case.$audit_kind"
            fi
        done
    done
done
