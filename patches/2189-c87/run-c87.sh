#!/usr/bin/env bash
set -euo pipefail
cd /workspace/tcl-lsp
source /tmp/tcl-batch-validation/env.sh
export CARGO_PROFILE_DEV_INCREMENTAL=false CARGO_PROFILE_TEST_INCREMENTAL=false CARGO_BUILD_JOBS=3
export TCL_TOMMATH_DIR="$PWD/tmp/tcl9.0.4/libtommath" LC_ALL=C.UTF-8
unset TCL_LIBRARY TCLTEST_OPTIONS
review=/tmp/tcl-since-225/2189/review
out=$review/c87-refine
if [[ $(df -Pm / | awk 'NR == 2 { print $4 }') -lt 8192 ]]; then rm -rf target/debug/incremental; fi
focused=package_unknown_provide_and_loader_order_matches_release
run_logged() {
    local log=$1
    shift
    local outcome=0
    "$@" > "$out/$log" 2>&1 || outcome=$?
    printf '%s exit %s\n' "$log" "$outcome"
    if ((outcome!=0)); then
        rg -n '^error|^warning|FAILED|panicked' "$out/$log" | cut -c1-240 || tail -24 "$out/$log"
        return "$outcome"
    fi
}
run_surface() {
    local phase=$1 release=$2 surface=$3 fixture=$4
    local -a runner
    case $surface in
      C) runner=("$TCL_PROBE_TCLSH_DIR/tclsh$release");;
      native) runner=(target/debug/tclvm --tcl-version "$release");;
      standalone) runner=(target/debug/examples/run_script --tcl-version "$release");;
    esac
    local stem="$out/$phase-$fixture-$surface-$release" status=0
    "${runner[@]}" "$review/unknown-direct-provide$fixture.tcl" >"$stem.stdout" 2>"$stem.stderr" || status=$?
    printf '%s\n' "$status" >"$stem.status"
}
run_pairs() {
    local phase=$1 release surface fixture suffix
    for release in 8.4 8.5 8.6 9.0 9.1; do
      for fixture in '' '-controls'; do
        for surface in C native standalone; do
          run_surface "$phase" "$release" "$surface" "$fixture"
        done
        for surface in native standalone; do
          local before="$out/$phase-$fixture-C-$release" actual="$out/$phase-$fixture-$surface-$release"
          if [[ $phase == after ]]; then
            for suffix in stdout stderr status; do cmp "$before.$suffix" "$actual.$suffix"; done
          else
            if diff -u "$before.stdout" "$actual.stdout" >"$actual.diff"; then continue; fi
            printf '%s %s %s %s\n' "$phase" "$release" "$surface" "$fixture"
          fi
        done
      done
    done
}
build_products() {
    local phase=$1
    run_logged "build-c87-native-$phase.log" cargo build -q -p tcl-vm-cli
    run_logged "build-c87-standalone-$phase.log" cargo build --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --example run_script
}
case ${1:?phase} in
  red)
    build_products before
    run_pairs before
    for release in 8.6 9.0; do
      rg -qx '0 2\.0 2\.0' "$out/before--C-$release.stdout"
      rg -qx '1 \{can.t find package direct 2\.0\} 2\.0' "$out/before--standalone-$release.stdout"
      rg -qx 'direct_and_load 0 2\.0 2\.0 no' "$out/before--controls-native-$release.stdout"
    done
    git apply "$out/c87-test-first-corrected.patch"
    if run_logged test-c87-native-before.log cargo test -q -p tcl-vm --test package_diagnostics_e2e "$focused" -- --exact; then exit 1; fi
    rg -q 'assertion `left == right` failed' "$out/test-c87-native-before.log"
    if run_logged test-c87-standalone-before.log cargo test --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --lib "$focused"; then exit 1; fi
    rg -q 'assertion `left == right` failed' "$out/test-c87-standalone-before.log"
    ;;
  green)
    git apply "$out/c87-fix-only-review.patch"
    cargo fmt --all
    cargo fmt --manifest-path runtime/rust/Cargo.toml --all
    run_logged test-c87-native-after.log cargo test -q -p tcl-vm --test package_diagnostics_e2e "$focused" -- --exact
    run_logged test-c87-standalone-after.log cargo test --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --lib "$focused"
    build_products after
    run_pairs after
    run_logged full-c87-dialect.log cargo test -q -p tcl-dialect
    run_logged full-c87-tcl-vm.log cargo test -q -p tcl-vm
    run_logged full-c87-runtime.log make runtime-rust-test
    run_logged clippy-c87-runtime.log cargo clippy --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --all-targets -- -D warnings -A clippy::assert_is_empty
    run_logged clippy-c87.log cargo clippy -q --workspace --all-targets -- -D warnings -A clippy::assert_is_empty
    run_logged prep-pr-c87.log env CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu make NPROC=1 prep-pr
    git diff --check
    ;;
  *) exit 2 ;;
esac
