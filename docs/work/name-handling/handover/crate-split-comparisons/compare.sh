#!/usr/bin/env bash
# usage: compare.sh <dis|diag|opt> <outdir-from-run.sh>
# Diffs a run against the item 283 baseline in baselines-283.tar.gz.
set -euo pipefail
mode=$1; out=$(realpath "$2")
here=$(cd "$(dirname "$0")" && pwd)
base=$(mktemp -d); trap 'rm -rf "$base"' EXIT
tar -xzf "$here/baselines-283.tar.gz" -C "$base"
if diff -r "$base/$mode" "$out" > "$out.diff"; then
  echo "$mode: identical ($(ls "$base/$mode" | wc -l) files)"; rm -f "$out.diff"
else
  echo "$mode: differences in $(grep -c '^diff ' "$out.diff" || true) files; see $out.diff"; exit 1
fi
