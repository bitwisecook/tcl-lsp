#!/usr/bin/env bash
set -euo pipefail
cd /workspace/tcl-lsp
source /tmp/tcl-batch-validation/env.sh
export CARGO_PROFILE_DEV_INCREMENTAL=false CARGO_PROFILE_TEST_INCREMENTAL=false CARGO_BUILD_JOBS=3
export TCL_TOMMATH_DIR="$PWD/tmp/tcl9.0.4/libtommath" LC_ALL=C.UTF-8
unset TCL_LIBRARY TCLTEST_OPTIONS
out=/tmp/tcl-since-225/2189/review
if [[ $(df -Pm / | awk 'NR == 2 { print $4 }') -lt 8192 ]]; then rm -rf target/debug/incremental; fi
focused=package_unknown_receives_the_release_specific_requirements
malformed=tcl84_package_require_rejects_malformed_arity_before_callback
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
run_exact() {
    local phase=$1
    local library="$PWD/tmp/tcl9.0.4/library" test="$PWD/tmp/tcl9.0.4/tests/package.test"
    local engine status
    for engine in C VM; do
        local binary
        case "$engine" in C) binary="$TCL_PROBE_TCLSH_DIR/tclsh9.0";; VM) binary="$PWD/target/debug/examples/run_test";; esac
        status=0
        TCL_LIBRARY="$library" "$binary" "$test" -match 'package-3.15 package-3.16' > "$out/$phase-$engine.stdout" 2> "$out/$phase-$engine.stderr" || status=$?
        printf '%s\n' "$status" > "$out/$phase-$engine.status"
        rg '^package.test:' "$out/$phase-$engine.stdout"
    done
}
case ${1:?phase} in
    red)
        run_logged build-c78-before.log cargo build -q -p tcl-vm --example run_test
        run_exact fresh-before-c78
        run_logged build-c78-native-cli-before.log cargo build -q -p tcl-vm-cli
        run_logged build-c78-standalone-before.log cargo build --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --example run_script
        run_logged typed-c78-before.jsonl python3 "$out/replay-c78.py" "$PWD/target/debug" before
        rg -q $'Passed\t0\tSkipped\t401\tFailed\t2' "$out/fresh-before-c78-VM.stdout"
        git apply "$out/unknown-test-first.patch"
        git apply "$out/c78-malformed-test-only.patch"
        if run_logged test-c78-VM-before.log cargo test -q -p tcl-vm --test package_diagnostics_e2e "$focused" -- --exact; then
            printf '%s\n' 'The native test unexpectedly passed before the fix.' >&2
            exit 1
        fi
        rg -q 'assertion `left == right` failed' "$out/test-c78-VM-before.log"
        if run_logged test-c78-runtime-before.log cargo test --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --lib "$focused"; then
            printf '%s\n' 'The standalone test unexpectedly passed before the fix.' >&2
            exit 1
        fi
        rg -q 'assertion `left == right` failed' "$out/test-c78-runtime-before.log"
        if run_logged test-c78-VM-malformed-before.log cargo test -q -p tcl-vm --test package_diagnostics_e2e "$malformed" -- --exact; then
            printf '%s\n' 'The native malformed-arity test unexpectedly passed before the fix.' >&2
            exit 1
        fi
        rg -q 'assertion `left == right` failed' "$out/test-c78-VM-malformed-before.log"
        if run_logged test-c78-runtime-malformed-before.log cargo test --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --lib "$malformed"; then
            printf '%s\n' 'The standalone malformed-arity test unexpectedly passed before the fix.' >&2
            exit 1
        fi
        rg -q 'assertion `left == right` failed' "$out/test-c78-runtime-malformed-before.log"
        ;;
    green)
        git apply "$out/unknown-fix-only.patch"
        git apply "$out/c78-malformed-fix-delta.patch"
        git apply "$out/c78-review-doc.patch"
        cargo fmt --all
        cargo fmt --manifest-path runtime/rust/Cargo.toml --all
        run_logged test-c78-VM-after.log cargo test -q -p tcl-vm --test package_diagnostics_e2e "$focused" -- --exact
        run_logged test-c78-runtime-after.log cargo test --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --lib "$focused"
        run_logged test-c78-VM-malformed-after.log cargo test -q -p tcl-vm --test package_diagnostics_e2e "$malformed" -- --exact
        run_logged test-c78-runtime-malformed-after.log cargo test --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --lib "$malformed"
        run_logged build-c78-after.log cargo build -q -p tcl-vm --example run_test
        run_exact fresh-after-c78
        run_logged build-c78-native-cli-after.log cargo build -q -p tcl-vm-cli
        run_logged build-c78-standalone-after.log cargo build --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --example run_script
        run_logged typed-c78-after.jsonl python3 "$out/replay-c78.py" "$PWD/target/debug" after
        for suffix in stdout stderr status; do cmp "$out/fresh-after-c78-C.$suffix" "$out/fresh-after-c78-VM.$suffix"; done
        run_logged full-c78-dialect.log cargo test -q -p tcl-dialect
        run_logged full-c78-tcl-vm.log cargo test -q -p tcl-vm
        run_logged full-c78-runtime.log make runtime-rust-test
        run_logged clippy-c78-runtime.log cargo clippy --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --all-targets -- -D warnings -A clippy::assert_is_empty
        run_logged clippy-c78.log cargo clippy -q --workspace --all-targets -- -D warnings -A clippy::assert_is_empty
        run_logged prep-pr-c78.log env CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu make NPROC=1 prep-pr
        git diff --check
        ;;
    *) exit 2 ;;
esac
