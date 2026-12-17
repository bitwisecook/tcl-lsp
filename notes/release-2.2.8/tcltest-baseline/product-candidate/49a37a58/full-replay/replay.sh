#!/usr/bin/env bash
set -euo pipefail

merge_sha=$1
receipt_dir=$2
audit_dir=/workspace/tcl-lsp-chunk02-audit
baseline_dir="$audit_dir/notes/release-2.2.8/tcltest-baseline"
test "$(git rev-parse HEAD)" = "$merge_sha"
test -z "$(git status --porcelain --untracked-files=no)"
source /tmp/chunk02-gate-env.sh
export TCL_LSP_TCL_BIN_DIR=/workspace/tcl-lsp-chunk02-native/tmp/native-bin

mkdir -p "$receipt_dir"
make ensure-bigip-control-rs 2>&1 | tee "$receipt_dir/dependencies.log"
cargo build --locked -p tcl-cli -p tcl-lsp-server 2>&1 | tee "$receipt_dir/build.log"
sha256sum "$CARGO_TARGET_DIR/debug/tcl" "$CARGO_TARGET_DIR/debug/tcl-lsp-server" > "$receipt_dir/binary-hashes.txt"

python3 "$baseline_dir/native/replay.py" --repo-root "$PWD" --audit-root "$audit_dir" --output-dir "$receipt_dir/native" 2>&1 | tee "$receipt_dir/native.log"
cmp "$baseline_dir/native/results-all.tsv" "$receipt_dir/native/results.tsv"
mkdir "$receipt_dir/native-supplemental"
cp "$baseline_dir/native-supplemental/"{replay.py,selected-scripts.tcl} "$receipt_dir/native-supplemental/"
python3 "$receipt_dir/native-supplemental/replay.py" 2>&1 | tee "$receipt_dir/native-supplemental.log"
cmp "$baseline_dir/native-supplemental/results.tsv" "$receipt_dir/native-supplemental/results.tsv"

python3 "$baseline_dir/product/replay.py" --audit-root "$audit_dir" --worktree "$PWD" > "$receipt_dir/product.tsv" 2> "$receipt_dir/product-provenance.log"
python3 "$baseline_dir/product-candidate/compare.py" --audit-root "$audit_dir" "$receipt_dir/product.tsv" | tee "$receipt_dir/product-comparison.log"

mkdir "$receipt_dir/final-review"
cp "$baseline_dir/control-review/loop-and-concat-lsp.tcl" "$receipt_dir/final-review/"
python3 .claude/skills/tcl-probe/tcl_probe.py lsp diagnostics "$receipt_dir/final-review/loop-and-concat-lsp.tcl" \
    --server-bin "$CARGO_TARGET_DIR/debug/tcl-lsp-server" --language-id tcl8.6 --settle --json --require-fresh > "$receipt_dir/final-review/settled.json"
python3 - "$receipt_dir/final-review/settled.json" <<'PY'
import json
import sys
from pathlib import Path

data = json.loads(Path(sys.argv[1]).read_text())
assert not data['binary']['stale']
assert data['result']['publish'] == 'settled'
assert data['result']['count'] == 0
PY

control="$baseline_dir/control-review"
cp "$control/loop-guard/loop-guard.test" "$receipt_dir/final-review/"
cp "$control/completion-routes/repeating-loop.test" "$receipt_dir/final-review/"
cp "$control/completion-routes/reachable-break/reachable-break.test" "$receipt_dir/final-review/"
cp "$control/completion-routes/delayed-break/delayed-break.test" "$receipt_dir/final-review/"
cp "$control/completion-routes/traced-break/traced-break.test" "$receipt_dir/final-review/"
cp "$control/q02-8/prior-host-trace/prior-host.test" "$receipt_dir/final-review/"
cp "$control/q02-8/inline-trace/"{same-test,prior-test}.test "$receipt_dir/final-review/"
for fixture in loop-guard repeating-loop reachable-break delayed-break traced-break prior-host same-test prior-test; do
    python3 .claude/skills/tcl-probe/tcl_probe.py lsp diagnostics "$receipt_dir/final-review/$fixture.test" \
        --server-bin "$CARGO_TARGET_DIR/debug/tcl-lsp-server" --language-id tcl8.6 --settle --json --require-fresh \
        > "$receipt_dir/final-review/$fixture.json"
done
python3 - "$receipt_dir/final-review" <<'PYTHON'
import json
import sys
from pathlib import Path

root = Path(sys.argv[1])
expected = {
    'loop-guard': {'missingValue', 'unsetValue'},
    'repeating-loop': set(),
    'reachable-break': {'missing'},
    'traced-break': {'missing'},
    'prior-host': {'missing'},
    'delayed-break': {'missing'},
    'same-test': {'missing'},
    'prior-test': {'missing'},
}
for fixture, names in expected.items():
    data = json.loads((root / f'{fixture}.json').read_text())
    assert not data['binary']['stale'], fixture
    assert data['result']['publish'] == 'settled', fixture
    actual = {d['message'].split("'")[1] for d in data['result']['diagnostics'] if d['code'] == 'W210'}
    assert actual == names, (fixture, actual, names)
PYTHON

if test -n "${CHUNK02_NAMED_PLACES_REPLAY:-}"; then
    python3 "$CHUNK02_NAMED_PLACES_REPLAY" "$PWD" "$CARGO_TARGET_DIR" "$control" "$receipt_dir/named-places" \
        2>&1 | tee "$receipt_dir/named-places.log"
fi

if test -n "${CHUNK02_DECLARED_COMMAND_REPLAY:-}"; then
    bash "$CHUNK02_DECLARED_COMMAND_REPLAY" "$PWD" "$CARGO_TARGET_DIR" "$control/declared-command" "$receipt_dir/declared-command" \
        2>&1 | tee "$receipt_dir/declared-command.log"
fi

if test -n "${CHUNK02_COMPUTED_LOOP_REPLAY:-}"; then
    bash "$CHUNK02_COMPUTED_LOOP_REPLAY" "$PWD" "$CARGO_TARGET_DIR" "$control/computed-loop" "$receipt_dir/computed-loop" \
        2>&1 | tee "$receipt_dir/computed-loop.log"
fi

if test -n "${CHUNK02_RESOLVER_BODY_REPLAY:-}"; then
    python3 "$CHUNK02_RESOLVER_BODY_REPLAY" --worktree "$PWD" --target-dir "$CARGO_TARGET_DIR"         --native-fixture "$control/resolver-body/resolver-body.test" --output-dir "$receipt_dir/resolver-body"         2>&1 | tee "$receipt_dir/resolver-body.log"
fi

test "$(git rev-parse HEAD)" = "$merge_sha"
test -z "$(git status --porcelain --untracked-files=no)"
