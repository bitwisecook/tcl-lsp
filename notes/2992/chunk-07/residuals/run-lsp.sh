#!/usr/bin/env bash
set -euo pipefail

# Run from the Rust product worktree with its freshly built server as argument 1.
server=${1:?pass the fresh tcl-lsp-server path}
profile=${2:-tcl9.0}
receipt_dir=$(cd "$(dirname "$0")" && pwd)
fixtures="$receipt_dir/fixtures"
probe=.claude/skills/tcl-probe/tcl_probe.py
captures=${3:-"$receipt_dir/lsp-captures/$profile"}

capture() {
    local label=$1
    shift
    local command=(python3 "$probe" lsp "$@" --server-bin "$server" --language-id "$profile" --require-fresh --json)
    if [[ ${PRINT_PROBES:-0} == 1 ]]; then
        printf '%q ' "${command[@]}"
        printf '\n'
        return
    fi
    mkdir -p "$captures"
    "${command[@]}" > "$captures/$label.json" 2> "$captures/$label.stderr"
}

for variant in export map; do
    workspace="$fixtures/C202/$variant"
    a="$workspace/a.tcl"
    b="$workspace/b.tcl"
    capture "C202-$variant-references" references "$a" 1 9 --server-dir "$workspace" --also-open "$b"
    capture "C202-$variant-definition" definition "$b" 0 12 --server-dir "$workspace" --also-open "$a"
    capture "C202-$variant-rename" rename "$a" 1 9 --server-dir "$workspace" --also-open "$b" --new-name worker
done
workspace="$fixtures/C202/export"
capture C202-export-rename-job rename "$workspace/a.tcl" 1 9 --server-dir "$workspace" --also-open "$workspace/b.tcl" --new-name job
capture C202-export-rename-from-call rename "$workspace/b.tcl" 0 12 --server-dir "$workspace" --also-open "$workspace/a.tcl" --new-name job

same_file() {
    local label=$1 file=$2 decl_line=$3 call_line=$4 call_col=$5
    capture "$label-references" references "$file" "$decl_line" 9
    capture "$label-definition" definition "$file" "$call_line" "$call_col"
    capture "$label-rename" rename "$file" "$decl_line" 9 --new-name worker
}

same_file C203 "$fixtures/C203/original/loadorder.tcl" 2 0 20
same_file C209 "$fixtures/C209/original/ctl.tcl" 1 5 26
same_file C209-global-control "$fixtures/C209/global-control/gc.tcl" 1 5 20
capture C209-rename-job rename "$fixtures/C209/original/ctl.tcl" 1 9 --new-name job
same_file C210 "$fixtures/C210/original/reset.tcl" 1 6 11
same_file C210-control "$fixtures/C210/control/control.tcl" 1 5 11
