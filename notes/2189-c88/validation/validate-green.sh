#!/usr/bin/env bash
set -euo pipefail
cd /workspace/tcl-lsp
session=/tmp/tcl-since-225/2189/c88-session
source /tmp/tcl-batch-validation/env.sh
unset CARGO_INCREMENTAL TCL_LIBRARY TCLTEST_OPTIONS CARGO_BUILD_TARGET
export CARGO_PROFILE_DEV_INCREMENTAL=false CARGO_PROFILE_TEST_INCREMENTAL=false CARGO_BUILD_JOBS=3
export TCL_TOMMATH_DIR="$PWD/tmp/tcl9.0.5/libtommath"
export TCL_LSP_TCL_BIN_DIR=/tmp/tcl-since-225/2189/review/ref-bin-9.0.5
export TCL_PROBE_TCLSH_DIR="$TCL_LSP_TCL_BIN_DIR" PATH="$TCL_LSP_TCL_BIN_DIR:$PATH"
run() {
    local name=$1
    shift
    "$@" 2>&1 | tee "$session/$name.log"
}
test "$(git branch --show-current)" = codex/package-loader-2189-166b8926
if [[ ${1:-} != resume-after-product ]]; then
    run fmt cargo fmt --all
    run fmt-runtime cargo fmt --manifest-path runtime/rust/Cargo.toml
    run run-green bash "$session/run-final.sh" green
    run replay-frames-green bash "$session/replay-frames.sh" green
fi
run build-test-runner cargo build -q -p tcl-vm --example run_test
library="$PWD/tmp/tcl9.0.5/library"
upstream="$PWD/tmp/tcl9.0.5/tests/package.test"
TCL_LIBRARY="$library" target/debug/examples/run_test "$upstream" > "$session/upstream-9.0.5-green.stdout" 2> "$session/upstream-9.0.5-green.stderr"
rg '^package.test:' "$session/upstream-9.0.5-green.stdout"
python3 - "$session/upstream-9.0.5-red.stdout" "$session/upstream-9.0.5-green.stdout" <<'UPSTREAM'
from pathlib import Path
import re
import sys

pattern = re.compile(r'^==== (package-[^ ]+) .* FAILED$', re.MULTILINE)
before, after = (Path(name).read_text() for name in sys.argv[1:])
previous = set(pattern.findall(before))
current = set(pattern.findall(after))
print(f"New package.test failures: {sorted(current - previous)}")
if current - previous:
    raise SystemExit(1)
UPSTREAM
run full-dialect cargo test -q -p tcl-dialect
run full-vm cargo test -q -p tcl-vm
run full-vm-cli cargo test -q -p tcl-vm-cli
run full-runtime make NPROC=1 runtime-rust-test
run strict-clippy cargo clippy -q --workspace --all-targets -- -D warnings -A clippy::assert_is_empty
run rust-check make NPROC=1 rust-check
run prep-pr env CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu make NPROC=1 prep-pr
git diff --check
