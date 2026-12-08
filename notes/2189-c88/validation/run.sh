#!/usr/bin/env bash
# C88 test-first red/green replay for the current checkout.
# Run from the checkout root after the C93 push and the corresponding C88
# patch is staged. This script never edits the repository.
#
# After a green replay, run the full relevant gates separately:
#   cargo test -p tcl-dialect
#   cargo test -p tcl-vm
#   cargo test -p tcl-vm-cli
#   make runtime-rust-test
#   make rust-check
# Capture long gate output with tee to /tmp and inspect for failures.
set -euo pipefail

phase=${1:?usage: c88-run.sh red|green}
case "$phase" in
    red|green) ;;
    *) echo "phase must be red or green" >&2; exit 2 ;;
esac

repo=$(git rev-parse --show-toplevel)
cd "$repo"
source /tmp/tcl-batch-validation/env.sh
unset CARGO_INCREMENTAL TCL_LIBRARY TCLTEST_OPTIONS
export CARGO_PROFILE_DEV_INCREMENTAL=false CARGO_PROFILE_TEST_INCREMENTAL=false
export CARGO_TARGET_DIR="$repo/target"
# No --target is passed: both builds use the host target and emit to debug/.
unset CARGO_BUILD_TARGET
export CARGO_BUILD_JOBS=3
available_kb=$(df -Pk "$repo" | awk 'NR == 2 { print $4 }')
if ((available_kb < 2 * 1024 * 1024)); then
    printf "Remaining build space is %s KiB\n" "$available_kb"
fi
export TCL_TOMMATH_DIR="$repo/tmp/tcl9.0.5/libtommath"
export LC_ALL=C.UTF-8

session=/tmp/tcl-since-225/2189/c88-session
fixtures="$session/fixtures-50"
refs=/tmp/tcl-since-225/2189/review/ref-bin-9.0.5
replay="$session/replay.py"
native="$CARGO_TARGET_DIR/debug/tclvm"
standalone="$CARGO_TARGET_DIR/debug/examples/run_script"
log="$session/replay-$phase.jsonl"

test -r "$replay" || { echo "missing replay script: $replay" >&2; exit 1; }
for path in "$refs/tclsh8.4" "$refs/tclsh8.5" "$refs/tclsh8.6" "$refs/tclsh9.0" "$refs/tclsh9.1"; do
    test -x "$path" || { echo "missing reference executable: $path" >&2; exit 1; }
done
fixture_count=$(find "$fixtures" -maxdepth 1 -type f -name '*.tcl' | wc -l)
test "$fixture_count" -eq 10 || { echo "expected 10 C88 fixtures, found $fixture_count" >&2; exit 1; }

# Build sequentially into this checkout's target directory, then use those
# exact fresh binary paths for every replay row.
cargo build -q -p tcl-vm-cli
test -x "$native" || { echo "missing fresh native binary: $native" >&2; exit 1; }
cargo build --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --example run_script
test -x "$standalone" || { echo "missing fresh standalone binary: $standalone" >&2; exit 1; }

if [[ $phase == red ]]; then
    python3 "$replay" "$fixtures" "$refs" "$native" "$standalone" --expect-differences > "$log"
else
    python3 "$replay" "$fixtures" "$refs" "$native" "$standalone" > "$log"
fi

python3 - "$phase" "$log" <<'PY'
import json
import sys

phase, path = sys.argv[1:]
rows = [json.loads(line) for line in open(path, encoding="utf-8")]
if len(rows) != 50:
    raise SystemExit(f"expected 50 fixture/release rows, got {len(rows)}")
actual = {
    (engine, row["fixture"], row["release"])
    for row in rows
    for engine in ("native", "standalone")
    if not row["match"][engine]
}
if phase == "green":
    expected = set()
else:
    expected = {
        ("native", "ordinary.tcl", "8.4"),
        ("native", "requirement_compatible.tcl", "8.4"),
    }
    for release in ("8.5", "8.6", "9.0", "9.1"):
        expected.add(("standalone", "ordinary.tcl", release))
        expected.add(("standalone", "requirement_compatible.tcl", release))
    for fixture in ("requirement_incompatible.tcl", "exact_selected.tcl", "no_provide.tcl"):
        for release in ("8.4", "8.5", "8.6", "9.0", "9.1"):
            expected.add(("standalone", fixture, release))
    expected.add(("native", "callback_only_wrong.tcl", "8.4"))
    for release in ("8.5", "8.6", "9.0", "9.1"):
        expected.add(("standalone", "callback_only_wrong.tcl", release))
    for release in ("8.4", "8.5", "8.6", "9.0", "9.1"):
        expected.add(("standalone", "callback_only_no_provide.tcl", release))
if actual != expected:
    missing = sorted(expected - actual)
    unexpected = sorted(actual - expected)
    raise SystemExit(f"{phase} mismatch set differs; missing={missing}; unexpected={unexpected}; replay={path}")
print(f"{phase}: 50 rows checked; native differences={sum(e == 'native' for e, _, _ in actual)}; standalone differences={sum(e == 'standalone' for e, _, _ in actual)}")
PY

expect_test_result() {
    local expected=$1
    local logfile=$2
    local test_name=$3
    shift 3
    local status=0
    "$@" > "$logfile" 2>&1 || status=$?
    if [[ $expected == red ]]; then
        if ((status == 0)) || ! rg -q "$test_name.*FAILED" "$logfile"; then
            echo "expected $test_name to fail; inspect $logfile" >&2
            exit 1
        fi
    else
        if ((status != 0)) || ! rg -q 'test result: ok' "$logfile"; then
            echo "expected $test_name to pass; inspect $logfile" >&2
            rg -n '^error|FAILED|panicked' "$logfile" | cut -c1-240 || true
            exit 1
        fi
    fi
}
if [[ $phase == red ]]; then
    expect_test_result red "$session/test-red-runtime.log" package_require_validates_selected_loader_version_per_release \
        cargo test --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --lib package_require_validates_selected_loader_version_per_release
    expect_test_result red "$session/test-red-vm.log" package_require_validates_selected_loader_version_per_release \
        cargo test -q -p tcl-vm --test package_diagnostics_e2e package_require_validates_selected_loader_version_per_release -- --exact
    expect_test_result red "$session/test-red-cli.log" tclvm_tcl84_accepts_an_unconstrained_ifneeded_version_mismatch \
        cargo test -q -p tcl-vm-cli --test package_require tclvm_tcl84_accepts_an_unconstrained_ifneeded_version_mismatch -- --exact
    expect_test_result red "$session/test-red-runtime-callback.log" package_require_validates_callback_registered_loader_without_direct_provide \
        cargo test --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --lib package_require_validates_callback_registered_loader_without_direct_provide
    expect_test_result red "$session/test-red-vm-callback.log" package_require_validates_callback_registered_loader_without_direct_provide \
        cargo test -q -p tcl-vm --test package_diagnostics_e2e package_require_validates_callback_registered_loader_without_direct_provide -- --exact
    expect_test_result red "$session/test-red-runtime-cleanup.log" package_require_failure_keeps_loader_for_retry_and_records_frame \
        cargo test --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --lib package_require_failure_keeps_loader_for_retry_and_records_frame
    expect_test_result red "$session/test-red-vm-cleanup.log" package_require_failure_keeps_loader_for_retry_and_records_frame \
        cargo test -q -p tcl-vm --test package_diagnostics_e2e package_require_failure_keeps_loader_for_retry_and_records_frame -- --exact
else
    expect_test_result green "$session/test-green-runtime.log" package_require_validates_selected_loader_version_per_release \
        cargo test --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --lib package_require_validates_selected_loader_version_per_release
    expect_test_result green "$session/test-green-vm.log" package_require_validates_selected_loader_version_per_release \
        cargo test -q -p tcl-vm --test package_diagnostics_e2e package_require_validates_selected_loader_version_per_release -- --exact
    expect_test_result green "$session/test-green-cli.log" tclvm_tcl84_accepts_an_unconstrained_ifneeded_version_mismatch \
        cargo test -q -p tcl-vm-cli --test package_require tclvm_tcl84_accepts_an_unconstrained_ifneeded_version_mismatch -- --exact
    expect_test_result green "$session/test-green-runtime-callback.log" package_require_validates_callback_registered_loader_without_direct_provide \
        cargo test --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --lib package_require_validates_callback_registered_loader_without_direct_provide
    expect_test_result green "$session/test-green-vm-callback.log" package_require_validates_callback_registered_loader_without_direct_provide \
        cargo test -q -p tcl-vm --test package_diagnostics_e2e package_require_validates_callback_registered_loader_without_direct_provide -- --exact
    expect_test_result green "$session/test-green-runtime-cleanup.log" package_require_failure_keeps_loader_for_retry_and_records_frame \
        cargo test --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --lib package_require_failure_keeps_loader_for_retry_and_records_frame
    expect_test_result green "$session/test-green-vm-cleanup.log" package_require_failure_keeps_loader_for_retry_and_records_frame \
        cargo test -q -p tcl-vm --test package_diagnostics_e2e package_require_failure_keeps_loader_for_retry_and_records_frame -- --exact
fi

echo "Replay log: $log"
