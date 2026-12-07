#!/usr/bin/env bash
set -euo pipefail
cd /workspace/tcl-lsp
source /tmp/tcl-batch-validation/env.sh
export CARGO_PROFILE_DEV_INCREMENTAL=false CARGO_PROFILE_TEST_INCREMENTAL=false CARGO_BUILD_JOBS=3
export TCL_TOMMATH_DIR="$PWD/tmp/tcl9.0.4/libtommath" LC_ALL=C.UTF-8
unset TCL_LIBRARY TCLTEST_OPTIONS
out=/tmp/tcl-since-225/new-intake/2763
if [[ $(df -Pm / | awk 'NR == 2 { print $4 }') -lt 8192 ]]; then rm -rf target/debug/incremental; fi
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
run_exact_option_row() {
    local phase=$1
    TCL_LIBRARY="$PWD/tmp/tcl9.0.4/library" target/debug/examples/run_test "$out/exact-option-upstream-row.test" > "$out/row-$phase-VM.stdout" 2> "$out/row-$phase-VM.stderr"
    rg '^exact-option-upstream-row.test:' "$out/row-$phase-VM.stdout"
}
run_pairs() {
    local phase=$1
    local profile method fixture
    for profile in 8.6 9.0; do
      for method in eval proc; do
        fixture="$out/dynamic-list-$method.tcl"
        target/debug/tclvm --tcl-version "$profile" "$fixture" > "$out/$phase-$method-VM-$profile.stdout" 2> "$out/$phase-$method-VM-$profile.stderr"
        if [[ $phase == after ]]; then
            cmp "$out/dynamic-$method-C-$profile.stdout" "$out/$phase-$method-VM-$profile.stdout"
            cmp "$out/dynamic-$method-C-$profile.stderr" "$out/$phase-$method-VM-$profile.stderr"
        else
            rg -qx '2 \{\{\} \{\}\}' "$out/$phase-$method-VM-$profile.stdout"
        fi
        printf '%s %s %s %s\n' "$phase" "$profile" "$method" "$(cat "$out/$phase-$method-VM-$profile.stdout")"
      done
    done
}
case ${1:?phase} in
  red)
    run_logged build-2763-vm-before.log cargo build -q -p tcl-vm-cli
    run_logged build-2763-runner-before.log cargo build -q -p tcl-vm --example run_test
    run_pairs before
    run_exact_option_row before
    rg -q $'Passed\t0\tSkipped\t0\tFailed\t1' "$out/row-before-VM.stdout"
    git apply "$out/test-first.patch"
    if run_logged test-2763-before.log cargo test -q -p tcl-vm --test cmd_collections_e2e 2763; then
        printf '%s\n' 'The test unexpectedly passed before correction.' >&2
        exit 1
    fi
    rg -q 'assertion `left == right` failed' "$out/test-2763-before.log"
    ;;
  green)
    git apply "$out/fix-only.patch"
    cargo fmt --all
    run_logged test-2763-after.log cargo test -q -p tcl-vm --test cmd_collections_e2e 2763
    run_logged build-2763-vm-after.log cargo build -q -p tcl-vm-cli
    run_logged build-2763-runner-after.log cargo build -q -p tcl-vm --example run_test
    run_pairs after
    run_exact_option_row after
    cmp "$out/upstream-exact-option-C-9.0.stdout" "$out/row-after-VM.stdout"
    cmp "$out/upstream-exact-option-C-9.0.stderr" "$out/row-after-VM.stderr"
    run_logged full-2763-tcl-compiler.log cargo test -q -p tcl-compiler
    run_logged full-2763-tcl-vm.log cargo test -q -p tcl-vm
    run_logged clippy-2763.log cargo clippy -q --workspace --all-targets -- -D warnings -A clippy::assert_is_empty
    run_logged prep-pr-2763.log env CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu make NPROC=1 prep-pr
    git diff --check
    ;;
  *) exit 2 ;;
esac
