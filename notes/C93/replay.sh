#!/usr/bin/env bash
set -euo pipefail
root=/tmp/tcl-since-225/2733/c93-session
phase=${1:?before or after}
server=$(realpath "${2:?server binary path}")
output="$root/$phase"
mkdir -p "$output"
git rev-parse HEAD > "$output/git-head.txt"
git diff > "$output/source.patch"
sha256sum "$server" > "$output/binary.sha256"
probe=.claude/skills/tcl-probe/tcl_probe.py
for fixture in "$root"/fixtures/*; do
  name=${fixture##*/}
  case "$name" in
    plain|outer-quoted|proc-control) needle='string le' ;;
    grouped-head) needle='"string" le' ;;
    qualified) needle='::string le' ;;
    *) needle='clock s' ;;
  esac
  python3 "$probe" lsp completion --json --require-fresh --server-bin "$server" --server-dir "$fixture" --at "$needle" --offset "${#needle}" "$fixture"/test.* > "$output/$name.json"
done
jq -r 'input_filename as $file | .result as $result | [($file | split("/") | last), $result.count, ([($result.items // [])[] | select(.label=="scan" or .label=="seconds" or .label=="length") | (.label + " " + (.detail // ""))] | join(" | "))] | @tsv' "$output"/*.json
