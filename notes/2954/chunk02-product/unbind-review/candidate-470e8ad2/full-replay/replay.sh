#!/usr/bin/env bash
set -euo pipefail

merge_sha=$1
receipt_dir=$2
audit_dir=/workspace/tcl-lsp-chunk02-audit
native_dir="$audit_dir/notes/2954/chunk02-native"
product_dir="$audit_dir/notes/2954/chunk02-product"
test "$(git rev-parse HEAD)" = "$merge_sha"
test -z "$(git status --porcelain --untracked-files=no)"
source /tmp/chunk02-gate-env.sh
export TCL_LSP_TCL_BIN_DIR=/workspace/tcl-lsp-chunk02-native/tmp/native-bin

mkdir -p "$receipt_dir"
make ensure-bigip-control-rs 2>&1 | tee "$receipt_dir/dependencies.log"
cargo build --locked -p tcl-cli -p tcl-lsp-server 2>&1 | tee "$receipt_dir/build.log"
sha256sum "$CARGO_TARGET_DIR/debug/tcl" "$CARGO_TARGET_DIR/debug/tcl-lsp-server" > "$receipt_dir/binary-hashes.txt"
python3 "$native_dir/replay.py" --audit-root "$audit_dir" --output-dir "$receipt_dir/native" 2>&1 | tee "$receipt_dir/native.log"
cmp "$native_dir/results.tsv" "$receipt_dir/native/results.tsv"
python3 "$product_dir/replay.py" --audit-root "$audit_dir" --worktree "$PWD" --target-dir "$CARGO_TARGET_DIR" \
    --output-dir "$receipt_dir/product" --expect-head "$merge_sha" --lsp-dialect tcl8.6 --batch-cli C213 --jobs 2 2>&1 | tee "$receipt_dir/product.log"
python3 "$product_dir/summarise.py" "$receipt_dir/product" | tee "$receipt_dir/product/summary.md"

python3 - "$receipt_dir/product/results.tsv" <<'PYTHON'
import csv
import sys

with open(sys.argv[1]) as source:
    rows = list(csv.DictReader(source, delimiter='\t'))
assert len(rows) == 280
assert all(row['cli_suppressed_w210_1based'] == '∅' for row in rows)
assert all(row['cli_focussed_w211_verdict'] == 'match' for row in rows)
paired = [row for row in rows if row['dialect'] == 'tcl8.6']
assert len(paired) == 56
assert all(row['cli_lsp_focussed_parity'] == 'agree' for row in paired)
for row in rows:
    allowed = {'match', 'anchor-gap'} if row['finding'] == 'C33' and row['fixture'] == 'a1.tcl' else {'match'}
    assert row['cli_w210_verdict'] in allowed, row
    if row['dialect'] == 'tcl8.6':
        assert row['lsp_w210_verdict'] in allowed, row
        assert row['lsp_focussed_w211_verdict'] == 'match', row
PYTHON

if test -n "${CHUNK02_ORDERED_UNBIND_REPLAY:-}"; then
    python3 "$CHUNK02_ORDERED_UNBIND_REPLAY" --worktree "$PWD" --target-dir "$CARGO_TARGET_DIR" \
        --fixtures "${CHUNK02_ORDERED_UNBIND_FIXTURES:-$product_dir/ordered-unbind-position}" --output-dir "$receipt_dir/ordered-unbind" 2>&1 | tee "$receipt_dir/ordered-unbind.log"
fi
bash "$product_dir/candidate-838ca484/nested-existence/replay.sh" "$PWD" "$receipt_dir/nested-existence" 2>&1 | tee "$receipt_dir/nested-existence.log"

test "$(git rev-parse HEAD)" = "$merge_sha"
test -z "$(git status --porcelain --untracked-files=no)"
