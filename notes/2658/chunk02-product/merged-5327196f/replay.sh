#!/usr/bin/env bash
set -euo pipefail

issue=$1
merge_sha=$2
receipt_dir=$3
audit_dir=/workspace/tcl-lsp-chunk02-audit
replay="$audit_dir/notes/2960/chunk02-product/replay.py"
test "$(git rev-parse HEAD)" = "$merge_sha"
test -z "$(git status --porcelain --untracked-files=no)"
source /tmp/chunk02-gate-env.sh
export TCL_LSP_TCL_BIN_DIR=/workspace/tcl-lsp-chunk02-native/tmp/native-bin

mkdir -p "$receipt_dir"
make ensure-bigip-control-rs 2>&1 | tee "$receipt_dir/dependencies.log"
cargo build --locked -p tcl-cli -p tcl-lsp-server 2>&1 | tee "$receipt_dir/build.log"
sha256sum "$CARGO_TARGET_DIR/debug/tcl" "$CARGO_TARGET_DIR/debug/tcl-lsp-server" > "$receipt_dir/binary-hashes.txt"

case "$issue" in
    2960)
        native="$audit_dir/notes/2960/chunk02-native"
        python3 "$native/replay.py" --output-dir "$receipt_dir/native" 2>&1 | tee "$receipt_dir/native.log"
        cmp "$native/results.tsv" "$receipt_dir/native/results.tsv"
        dialects=(--dialect tcl8.4 --dialect tcl8.5 --dialect tcl8.6 --dialect tcl9.0 --dialect tcl9.1)
        ;;
    2658)
        native="$audit_dir/notes/2658/chunk02-native"
        python3 "$native/replay.py" --output-dir "$receipt_dir/native" 2>&1 | tee "$receipt_dir/native.log"
        cmp "$native/results.tsv" "$receipt_dir/native/results.tsv"
        python3 - "$native/computed-trace" "$receipt_dir/computed-native" <<'PYTHON'
import csv
import os
from pathlib import Path
import subprocess
import sys

fixtures, receipts = map(Path, sys.argv[1:])
receipts.mkdir()
pins = Path(os.environ['TCL_LSP_TCL_BIN_DIR'])
with (fixtures / 'native.tsv').open() as streamed:
    expected = list(csv.DictReader(streamed, delimiter='\t'))
assert len(expected) == 20
for row in expected:
    patchlevel = row['Tcl patchlevel']
    release = '.'.join(patchlevel.split('.')[:2])
    shell = pins / f'tclsh{release}'
    fixture = fixtures / f"{row['fixture']}.tcl"
    result = subprocess.run([shell, fixture], timeout=6, capture_output=True)
    stem = receipts / f"{row['fixture']}-{patchlevel}"
    stem.with_name(stem.name + '.stdout').write_bytes(result.stdout)
    stem.with_name(stem.name + '.stderr').write_bytes(result.stderr)
    assert result.returncode == int(row['exit']), row
    assert result.stderr.decode().splitlines()[0] == row['first error'], row
print('All 20 computed-trace native controls matched')
PYTHON
        dialects=(--dialect tcl8.6 --dialect tcl9.0)
        ;;
    *) printf 'Unsupported issue %s\n' "$issue" >&2; exit 2 ;;
esac
python3 "$replay" --issue "$issue" --audit "$audit_dir" --worktree "$PWD" --bin-dir "$CARGO_TARGET_DIR/debug" \
    --output "$receipt_dir/product" "${dialects[@]}" 2>&1 | tee "$receipt_dir/product.log"

if test "$issue" = 2960; then
    cmp "$audit_dir/notes/2960/chunk02-product/candidate-e44f76bc/results.tsv" "$receipt_dir/product/results.tsv"
    python3 "$audit_dir/notes/2960/chunk02-product/candidate-e44f76bc/replay-minimal.py" --worktree "$PWD" --bin-dir "$CARGO_TARGET_DIR/debug" \
        --fixtures "$audit_dir/notes/2960/chunk02-product/candidate-e44f76bc/minimal-fixtures" \
        --receipt-dir "$receipt_dir/duplicate-formal" 2>&1 | tee "$receipt_dir/duplicate-formal.log"
    legacy="$audit_dir/notes/2960/chunk02-product/legacy-ci-control"
    python3 .claude/skills/tcl-probe/tcl_probe.py diag "$legacy/legacy-a0.tcl" "$legacy/legacy-a3.tcl" \
        --tcl-bin "$CARGO_TARGET_DIR/debug/tcl" --require-fresh --json --show-suppressed --code W210 \
        --dialect tcl8.4 --dialect tcl8.5 --dialect tcl8.6 --dialect tcl9.0 --dialect tcl9.1 \
        > "$receipt_dir/legacy-control.json"
    python3 - "$receipt_dir/legacy-control.json" <<'PYTHON'
import json
import sys
from pathlib import Path

replay = json.loads(Path(sys.argv[1]).read_text())
assert not replay['binary']['stale']
rows = replay['diagnostics']
assert len(rows) == 5
assert all(
    Path(row['file']).name == 'legacy-a3.tcl'
    and not row['suppressed']
    and (row['line1'], row['col1']) == (12, 12)
    and "'msg'" in row['message']
    for row in rows
), rows
PYTHON
else
    cmp "$audit_dir/notes/2658/chunk02-product/candidate-results.tsv" "$receipt_dir/product/results.tsv"
fi

test "$(git rev-parse HEAD)" = "$merge_sha"
test -z "$(git status --porcelain --untracked-files=no)"
