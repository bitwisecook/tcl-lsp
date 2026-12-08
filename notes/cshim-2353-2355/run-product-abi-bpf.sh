#!/usr/bin/env bash
set -euo pipefail

cd /workspace/tcl-lsp
session=/tmp/tcl-since-225/2189/c88-session
test -s "$session/pushed-head.txt"
test -z "$(git status --porcelain)"
git fetch origin rust
git checkout -B codex/verify-abi-bpf-166b8926 origin/rust
test -z "$(git status --porcelain)"
proof=$(git rev-parse HEAD)
git merge-base --is-ancestor 171fb40cb "$proof"
git merge-base --is-ancestor 1064f17bc "$proof"
git merge-base --is-ancestor 1890e99cf "$proof"

source /tmp/tcl-batch-validation/env.sh
export TCL_LSP_TCL_BIN_DIR=/tmp/tcl-since-225/2189/review/ref-bin-9.0.5
export TCL_PROBE_TCLSH_DIR="$TCL_LSP_TCL_BIN_DIR"
export PATH="$TCL_LSP_TCL_BIN_DIR:$PATH"
export TCL_TOMMATH_DIR="$PWD/tmp/tcl9.0.5/libtommath"
export CARGO_PROFILE_DEV_INCREMENTAL=false CARGO_PROFILE_TEST_INCREMENTAL=false CARGO_BUILD_JOBS=3
unset CARGO_BUILD_TARGET
export TCL_PROOF_REV="$proof"
export TCL_PROOF_TARGET="$CARGO_TARGET_DIR"
export TCL_PROOF_OUT="/tmp/tcl-since-225/cshim-2353-2355-fresh-${proof:0:12}"

bash /tmp/2378-fresh-product.sh
bash /tmp/cshim-2353-2355-evidence.sh
oracle=/tmp/cshim-pkga-oracle-2353
cargo build -q -p tcl-vm-cli --features static-extensions 2>&1 | tee "$TCL_PROOF_OUT/cshim-cli-build.log"
product="$CARGO_TARGET_DIR/debug/tclvm"
sha256sum "$product" "$oracle/body.tcl" >"$TCL_PROOF_OUT/cshim-cli-hashes.txt"
printf 'load {} Pkga\n' > "$TCL_PROOF_OUT/cshim-cli-witness.tcl"
cat "$oracle/body.tcl" >> "$TCL_PROOF_OUT/cshim-cli-witness.tcl"
status=0
"$product" --tcl-version 9.0 --static-extensions "$TCL_PROOF_OUT/cshim-cli-witness.tcl" >"$TCL_PROOF_OUT/cshim-cli.stdout" 2>"$TCL_PROOF_OUT/cshim-cli.stderr" || status=$?
printf '%s\n' "$status" > "$TCL_PROOF_OUT/cshim-cli.status"
for oracle_release in 9.0.4 9.0.5; do
    for stream in stdout stderr status; do
        cmp "$TCL_PROOF_OUT/cshim-cli.$stream" "$oracle/$oracle_release/$stream"
    done
    printf 'Exact #2353 native CLI C extension matches pinned Tcl %s stdout, stderr and exit\n' "$oracle_release"
done | tee "$TCL_PROOF_OUT/cshim-cli-comparison.txt"
printf 'Fresh BPF and native ABI verification completed on %s\n' "$proof"
