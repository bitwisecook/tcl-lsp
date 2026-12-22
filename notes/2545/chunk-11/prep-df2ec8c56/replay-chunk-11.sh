#!/usr/bin/env bash
set -eo pipefail
if [[ $# != 1 ]]; then
    echo 'usage: replay-chunk-11.sh OUT' >&2
    exit 2
fi
output="$1"
mkdir -p "$output"
source /workspace/scratch/tcl-lsp-11/build-env.sh
export CARGO_BUILD_JOBS=3 CARGO_PROFILE_TEST_DEBUG=0
export TCL_TOMMATH_DIR=/workspace/tcl-lsp-worktrees/3026/tmp/tcl9.0.5/libtommath
export TCL_LSP_TCL_ROOT90=/workspace/tcl-lsp-worktrees/3026/tmp/tcl9.0.5
export TCL_PROBE_TCLSH_DIR=/workspace/scratch/tcl-lsp-11/tcl-bin
archived=/workspace/scratch/tcl-lsp-11/tcl-extra
audit=/workspace/tcl-lsp-worktrees/11-audit/notes
scope="$audit/2545/chunk-11"
fixtures=rust/tcl-vm/tests/data
replay="$audit/3013/chunk-11/replay.py"

git log -1 --format='%H%n%T%n%P' > "$output/commit.txt"
git diff --exit-code && git diff --cached --exit-code
make ensure-bigip-control-rs 2>&1 | tee "$output/bigip-build.log"
cargo build --locked -p tcl-vm-cli -p tcl-cli -p tcl-lsp-server 2>&1 | tee "$output/cli-build.log"
cargo build --locked --manifest-path runtime/rust/Cargo.toml --example run_script 2>&1 | tee "$output/standalone-build.log"
sha256sum target/debug/{tcl,tclvm,tcl-lsp-server,examples/run_script} > "$output/products.sha256"

python3 "$replay" . "$TCL_PROBE_TCLSH_DIR" "$archived" "$output/array.json" --fixture "$fixtures/tclsh_parity/array_ensemble.tcl" | tee "$output/array.txt"
python3 "$replay" . "$TCL_PROBE_TCLSH_DIR" "$archived" "$output/locals.json" --fixture "$scope/ordered-locals.tcl" --engine tclvm | tee "$output/locals.txt"
python3 "$replay" . "$TCL_PROBE_TCLSH_DIR" "$archived" "$output/storage.json" --fixture "$fixtures/array_default_storage.tcl" --engine tclvm --profile 9.0 --profile 9.1 | tee "$output/storage.txt"
python3 "$replay" . "$TCL_PROBE_TCLSH_DIR" "$archived" "$output/element-alias-indexed-write.json" --fixture "$scope/prep-5594cccae/element-alias-indexed-write.tcl" --engine tclvm --profile 9.0 --profile 9.1 | tee "$output/element-alias-indexed-write.txt"
python3 "$replay" . "$TCL_PROBE_TCLSH_DIR" "$archived" "$output/linked-cells.json" | tee "$output/linked-cells.txt"
python3 "$replay" . "$TCL_PROBE_TCLSH_DIR" "$archived" "$output/c241-dict.json" --fixture "$fixtures/tclsh_parity/builtin_dict_ensemble.tcl" | tee "$output/c241-dict.txt"
python3 "$replay" . "$TCL_PROBE_TCLSH_DIR" "$archived" "$output/c241-array-arity.json" --fixture "$scope/prep-5594cccae/array-invocation-arity.tcl" | tee "$output/c241-array-arity.txt" || test -s "$output/c241-array-arity.json"
python3 - "$output/c241-array-arity.json" "$scope/prep-5594cccae/c241-array-arity.json" <<'PY'
import json
import sys
from pathlib import Path

actual, prepared = [json.loads(Path(path).read_text())["comparisons"] for path in sys.argv[1:]]
assert actual == prepared, "Array arity differs from the recorded preparation"
print("Array arity repeats the known residuals without change.")
PY
python3 .claude/skills/tcl-probe/tcl_probe.py diag --require-fresh --show-suppressed --oracle --json --tcl-bin target/debug/tcl --dialect tcl8.4 --dialect tcl8.5 --dialect tcl8.6 --dialect tcl9.0 --dialect tcl9.1 "$fixtures/tclsh_parity/array_ensemble.tcl" > "$output/cli.json"
git diff --exit-code && git diff --cached --exit-code
