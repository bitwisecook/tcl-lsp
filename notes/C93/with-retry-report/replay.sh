#!/usr/bin/env bash
set -euo pipefail
server=$(realpath "$1")
result=$2
mkdir -p "$result"
fixtures=/tmp/tcl-since-225/2733
probe=.claude/skills/tcl-probe/tcl_probe.py
for name in exact multiline screenshot-same-line screenshot-multiline string http; do
    case "$name" in
        string) source="$fixtures/issue-secondary/string.irule"; needle='string le'; label=length ;;
        http) source="$fixtures/issue-secondary/http.irule"; needle='HTTP::he'; label=HTTP::header ;;
        *) source="$fixtures/$name/test.irule"; needle='clock s'; label= ;;
    esac
    python3 "$probe" lsp completion --json --require-fresh --server-bin "$server" \
        --server-dir "$(dirname "$source")" --at "$needle" --offset "${#needle}" "$source" > "$result/$name.json"
    if [[ -n $label ]]; then
        jq -e --arg label "$label" 'any(.result.items[]; .label == $label)' "$result/$name.json" >/dev/null
    else
        jq -e '[.result.items[] | [.label,.detail]] == [["scan","Parse a date/time string."],["seconds","Return current time in seconds."]]' "$result/$name.json" >/dev/null
    fi
done
jq -r '[input_filename,.result.count,([.result.items[].label] | join(", "))] | @tsv' "$result"/*.json
