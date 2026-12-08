#!/usr/bin/env bash
set -euo pipefail
cd /workspace/tcl-lsp
p=/tmp/tcl-since-225/2417-product-session
source /tmp/tcl-batch-validation/env.sh
export TCL_LSP_TCL_BIN_DIR=/tmp/tcl-since-225/2189/review/ref-bin-9.0.5
export TCL_PROBE_TCLSH_DIR="$TCL_LSP_TCL_BIN_DIR"
export PATH="$TCL_LSP_TCL_BIN_DIR:$PATH"
export TCL_TOMMATH_DIR="$PWD/tmp/tcl9.0.5/libtommath"
export CARGO_PROFILE_DEV_INCREMENTAL=false CARGO_PROFILE_TEST_INCREMENTAL=false CARGO_BUILD_JOBS=2
export XDG_CONFIG_HOME="$p/absent-config"
unset CARGO_BUILD_TARGET

test "$(git branch --show-current)" = codex/function-unit-identity-2417-166b8926
test "$(git rev-parse HEAD)" = "$(cat "$p/base.txt")"
test -s "$p/red-explore.err"
test "$(git diff --name-only)" = rust/tcl-cli/tests/value_transfers_cli.rs
git apply --check "$p/crash-only-test-update.patch"
git apply "$p/crash-only-test-update.patch"
cargo fmt --all 2>&1 | tee "$p/crash-only-fmt-red.log"
set +e
cargo test -q -p tcl-cli --test value_transfers_cli top 2>&1 | tee "$p/crash-only-test-red.log"
status=${PIPESTATUS[0]}
set -e
test "$status" -eq 101
rg -q 'test result: FAILED\. 0 passed; 2 failed' "$p/crash-only-test-red.log"
rg -q 'index out of bounds' "$p/crash-only-test-red.log"
git apply --check "$p/crash-only-implementation.patch"
git apply "$p/crash-only-implementation.patch"
cargo fmt --all 2>&1 | tee "$p/crash-only-fmt-green.log"
cargo test -q -p tcl-cli --test value_transfers_cli top 2>&1 | tee "$p/crash-only-test-green.log"
cargo build -q -p tcl-cli -p tcl-lsp-server --target x86_64-unknown-linux-gnu 2>&1 | tee "$p/build-green.log"
cli="$CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/debug/tcl"
server="$CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/debug/tcl-lsp-server"
probe=.claude/skills/tcl-probe/tcl_probe.py
for version in 8.6 9.0; do
    python3 "$probe" diag "$p/witness.tcl" "$p/control.tcl" --dialect "tcl$version" --oracle --show-suppressed --require-fresh --json --tcl-bin "$cli" >"$p/green-$version-cli.json"
    for file in witness control; do
      python3 "$probe" lsp diagnostics "$p/lsp-workspace/$file.tcl" --settle --language-id "tcl$version" --require-fresh --json --server-dir "$p/lsp-workspace" --server-bin "$server" >"$p/green-$version-$file-lsp.json"
    done
done
for file in witness control namespaces; do
    "$cli" explore --source "$(cat "$p/$file.tcl")" --show interproc --text --no-colour >"$p/green-$file-explore.out" 2>"$p/green-$file-explore.err"
    "$cli" dataflow --source "$(cat "$p/$file.tcl")" --dialect tcl8.6 --json >"$p/green-$file-dataflow.json" 2>"$p/green-$file-dataflow.err"
done
git diff --check
printf '%s\n' 'The two crash-only product tests pass, and fresh CLI and LSP return valid results' > "$p/green-complete.txt"
