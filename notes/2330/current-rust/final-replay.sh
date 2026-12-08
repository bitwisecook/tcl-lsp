#!/usr/bin/env bash
set -euo pipefail
root=/tmp/tcl-since-225/2330
source /tmp/tcl-batch-validation/env.sh
cd /workspace/tcl-lsp
unset CARGO_INCREMENTAL TCL_LIBRARY TCLTEST_OPTIONS
export CARGO_PROFILE_DEV_INCREMENTAL=false CARGO_PROFILE_TEST_INCREMENTAL=false CARGO_BUILD_JOBS=3
export TCL_LSP_TCL_BIN_DIR=/tmp/tcl-since-225/2189/review/ref-bin-9.0.5 TCL_TOMMATH_DIR="$PWD/tmp/tcl9.0.5/libtommath" LC_ALL=C.UTF-8
cargo build -q -p tcl-vm-cli --bin tclvm 2>&1 | tee "$root/final-vm-build.log"
cargo build -q --manifest-path runtime/rust/Cargo.toml -p tcl-runtime --example run_script 2>&1 | tee "$root/final-runtime-build.log"
sha256sum target/debug/tclvm target/debug/examples/run_script > "$root/final-binaries.sha256"
bash "$root/replay-on-session-tree.sh" after "$PWD/target" | tee "$root/final-exact.tsv"
bash "$root/replay-core-decoder-boundaries.sh" "$PWD/target" | tee "$root/final-boundaries.log"
bash "$root/replay-source-all-releases.sh" "$PWD/target" | tee "$root/final-release-matrix.log"
cd "$root/legacy-ingress.ieaJUA"
for release in 8.6 9.0; do
  /workspace/tcl-lsp/target/debug/examples/run_script --quiet --tcl-version "$release" outer.tcl > "standalone-final-$release.stdout" 2> "standalone-final-$release.stderr"
  cmp "$release.stdout" "standalone-final-$release.stdout"
  cmp "$release.stderr" "standalone-final-$release.stderr"
  printf '%s standalone isolated-surrogate control matches\n' "$release"
done
