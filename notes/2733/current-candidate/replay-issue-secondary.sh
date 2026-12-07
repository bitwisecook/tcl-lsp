#!/usr/bin/env bash
set -euo pipefail
source /tmp/tcl-batch-validation/env.sh
cd /workspace/tcl-lsp
audit_out=/tmp/tcl-since-225/2733/issue-secondary
audit_probe=.claude/skills/tcl-probe/tcl_probe.py
audit_server="$PWD/target/debug/tcl-lsp-server"
for audit_fixture in minimal string http; do
    case "$audit_fixture" in
        string) audit_col=20;;
        *) audit_col=18;;
    esac
    python3 "$audit_probe" lsp completion "$audit_out/$audit_fixture.irule" 1 "$audit_col" --language-id tcl-irule --json --require-fresh --server-bin "$audit_server" > "$audit_out/$audit_fixture-after.json"
    jq -r '[.file, (.result.items | map(.label) | join(","))] | @tsv' "$audit_out/$audit_fixture-after.json"
done
jq -e '.result.items | map(.label) == ["scan", "seconds"]' "$audit_out/minimal-after.json"
jq -e '.result.items | any(.label == "length")' "$audit_out/string-after.json"
jq -e '.result.items | any(.label == "HTTP::header")' "$audit_out/http-after.json"
