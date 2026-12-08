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
test -s "$p/green-complete.txt"
git apply --check "$p/typed-traversal.patch"
cp "$p/green-complete.txt" "$p/initial-green-complete.txt"
git apply "$p/typed-traversal.patch"
cargo fmt --all 2>&1 | tee "$p/fmt-final.log"
reclaim=/tmp/tcl-since-225/2291-product-session/reclaim-passed-harnesses.py
for crate in tcl-compiler tcl-lsp-core tcl-cli; do
    cargo test -q -p "$crate" 2>&1 | tee "$p/full-$crate.log"
    python3 "$reclaim" "$crate" "$p/full-$crate.log"
done
bash "$p/replay-green.sh" "$p"
python3 "$p/verify-green.py" | tee "$p/final-product.tsv"
cargo clippy -q --workspace --all-targets -- -D warnings -A clippy::assert_is_empty 2>&1 | tee "$p/strict-clippy.log"
make NPROC=1 rust-check 2>&1 | tee "$p/rust-check.log"
CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu make NPROC=1 prep-pr 2>&1 | tee "$p/prep-pr.log"
git diff --check
printf '%s\n' 'Full touched crate tests, exact product replays, strict Clippy and both push gates passed' > "$p/gates-complete.txt"
