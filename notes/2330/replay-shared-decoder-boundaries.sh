#!/usr/bin/env bash
set -euo pipefail
audit_target=$(realpath "${1:?target directory}")
audit_out=/tmp/tcl-since-225/2330
audit_refs=/tmp/tcl-since-225/2189/review/ref-bin-9.0.5
audit_results=$(mktemp -d "$audit_out/shared-boundary-replay.XXXXXX")
export LC_ALL=C.UTF-8
unset TCL_LIBRARY
cd "$audit_out/text-boundaries.7lyXRd"
capture() {
    local name=$1
    shift
    local status=0
    "$@" > "$audit_results/$name.stdout" 2> "$audit_results/$name.stderr" || status=$?
    printf '%s\n' "$status" > "$audit_results/$name.status"
}
for audit_ver in 8.6 9.0; do
    for audit_case in default boundaries additional; do
        audit_script=probe.tcl
        case "$audit_case" in
            default) audit_script="$audit_out/outer-default.tcl";;
            additional) audit_script=additional-boundary.tcl;;
        esac
        capture "c-$audit_ver-$audit_case" "$audit_refs/tclsh$audit_ver" "$audit_script"
        capture "vm-$audit_ver-$audit_case" "$audit_target/debug/tclvm" --tcl-version "$audit_ver" "$audit_script"
        capture "standalone-$audit_ver-$audit_case" "$audit_target/debug/examples/run_script" --quiet --tcl-version "$audit_ver" "$audit_script"
        for audit_kind in stdout stderr status; do
            for audit_adapter in vm standalone; do
                cmp "$audit_results/c-$audit_ver-$audit_case.$audit_kind" "$audit_results/$audit_adapter-$audit_ver-$audit_case.$audit_kind"
            done
        done
        printf '%s %s matched stdout, stderr and exit status in both runtimes\n' "$audit_ver" "$audit_case"
    done
done
printf 'Receipts %s\n' "$audit_results"
