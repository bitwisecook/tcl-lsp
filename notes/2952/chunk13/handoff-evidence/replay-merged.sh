#!/usr/bin/env bash
set -euo pipefail

merge_sha=$1
source /workspace/.toolchains/activate.sh
source scripts/dev/agent-build-env.sh
export CARGO_BUILD_JOBS=2 CARGO_PROFILE_TEST_DEBUG=0
export TCL_LSP_TCL_BIN_DIR=/workspace/tcl-lsp-chunk-13-native/tmp/reference-bin
export TCL_LSP_TCL_SOURCE_PARENT=/workspace/tcl-lsp-chunk-13-native/tmp
export PATH="$TCL_LSP_TCL_BIN_DIR:$PATH"
audit=/workspace/tcl-lsp-chunk-13-audit
results=tmp/chunk-13
fixture="$audit/notes/2822/follow-up/computed-return.tcl"
controls="$audit/notes/2952/chunk13/computed-return-controls.tcl"

git fetch origin rust
git merge-base --is-ancestor "$merge_sha" origin/rust
git switch --detach "$merge_sha"
test -z "$(git status --porcelain)"
test ! -e "$CARGO_TARGET_DIR/debug"
git rev-parse HEAD | tee "$results/merge-sha.txt"
cargo build --locked -p tcl-cli -p tcl-vm-cli --bin tcl --bin tclvm 2>&1 | tee "$results/2952-merged-build.log"
python3 "$audit/notes/2952/chunk13/replay-2952.py" "$CARGO_TARGET_DIR/debug/tclvm" \
    --reference "$TCL_LSP_TCL_BIN_DIR" | tee "$results/2952-merged-pinned-replay.txt"
python3 .claude/skills/tcl-probe/tcl_probe.py diag --require-fresh --show-suppressed --json \
    --dialect tcl8.4 --dialect tcl8.5 --dialect tcl8.6 --dialect tcl9.0 --dialect tcl9.1 \
    "$fixture" "$controls" > "$results/2952-merged-fresh-probe.json"
for profile in 8.4 8.5 8.6 9.0 9.1; do
    "$CARGO_TARGET_DIR/debug/tcl" dis --dialect "tcl$profile" "$fixture" \
        > "$results/2952-merged-dis-$profile.txt"
    rg -n 'incrStkImm' "$results/2952-merged-dis-$profile.txt"
done
cargo test --locked -p tcl-vm-cli --test top_level_e2e \
    returned_increment_uses_the_substituted_variable_name 2>&1 | tee "$results/2952-merged-regression.log"
test -z "$(git status --porcelain)"
