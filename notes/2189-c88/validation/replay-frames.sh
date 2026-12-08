#!/usr/bin/env bash
set -euo pipefail
cd /workspace/tcl-lsp
phase=${1:?red or green}
session=/tmp/tcl-since-225/2189/c88-session
fixture="$PWD/runtime/rust/tests/fixtures/c88_loader_retry.tcl"
for release in 8.4 8.5 8.6 9.0 9.1; do
    "$session/../review/ref-bin-9.0.5/tclsh$release" "$fixture" > "$session/frame-ref-$release.stdout" 2> "$session/frame-ref-$release.stderr"
    target/debug/tclvm --tcl-version "$release" "$fixture" > "$session/frame-native-$phase-$release.stdout" 2> "$session/frame-native-$phase-$release.stderr"
    target/debug/examples/run_script --quiet --tcl-version "$release" "$fixture" > "$session/frame-runtime-$phase-$release.stdout" 2> "$session/frame-runtime-$phase-$release.stderr"
    cmp "$session/frame-ref-$release.stdout" "$session/frame-native-$phase-$release.stdout"
    cmp "$session/frame-ref-$release.stdout" "$session/frame-runtime-$phase-$release.stdout"
    cmp "$session/frame-ref-$release.stderr" "$session/frame-native-$phase-$release.stderr"
    cmp "$session/frame-ref-$release.stderr" "$session/frame-runtime-$phase-$release.stderr"
    printf '%s\tstdout, stderr and exit match both products\n' "$release"
done
