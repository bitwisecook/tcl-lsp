#!/usr/bin/env bash
# Fresh #2378 product check. Run only after concurrent Cargo gates finish.
set -euo pipefail

repo=/workspace/tcl-lsp
archive=/tmp/tcl-since-225/2378-gate
evidence=/tmp/tcl-since-225/2378-fresh
mkdir -p "$evidence"
cd "$repo"

# Verify the revision-matched, clean checkout before using its binaries.
test -z "$(git status --porcelain)"
git rev-parse HEAD | tee "$evidence/head.txt"
git status --short --branch | tee "$evidence/status-before.txt"
git diff -- rust/bpf-tcl-ir/src/lower.rs rust/bpf-tcl/src/lib.rs \
  | tee "$evidence/relevant-diff.txt"

# The defensive no-node fallback is reachable with a hand-built CFG.
cargo test -q -p bpf-tcl-ir --lib bpf007_anchors_on_the_first_loop_in_source_order \
    2>&1 | tee "$evidence/owner-test.log"
rg -q '^test result: ok\. 1 passed; 0 failed; 0 ignored' "$evidence/owner-test.log"

# Build the exact product whose check command renders BPF007 with file position.
cargo build -p bpf-tcl --bin bpf-tcl 2>&1 | tee "$evidence/build.log"
bin="$repo/target/debug/bpf-tcl"
sha256sum "$bin" | tee "$evidence/binary.sha256"
readelf -n "$bin" | rg 'Build ID' | tee "$evidence/build-id.txt"

# check.py exercises while-only, multiple loops, reverse source order,
# nested while/for, a false leading arm, and a clean control; compare exact stderr/exit and JSON receipt.
python3 "$archive/check.py" "$bin" 2>&1 | tee "$evidence/product.json"

git rev-parse HEAD | tee "$evidence/head-after.txt"
git status --short --branch | tee "$evidence/status-after.txt"
