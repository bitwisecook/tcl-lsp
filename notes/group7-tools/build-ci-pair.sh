#!/usr/bin/env bash
# usage: build-ci-pair.sh TAG FIXPATCH  — builds ci tcl at HEAD minus FIXPATCH (base) and with it (fix)
set -eu
TAG=$1; PATCH=$2
B=/tmp/claude-0/s/428506627600/scratchpad/bin
cd /home/user/tcl-lsp
source scripts/dev/agent-build-env.sh >/dev/null
git apply -R "$PATCH"
cargo build --profile ci -p tcl-cli 2>&1 | tail -2
cp target/ci/tcl $B/tcl-ci-base-$TAG
git apply "$PATCH"
cargo build --profile ci -p tcl-cli 2>&1 | tail -2
cp target/ci/tcl $B/tcl-ci-fix-$TAG
echo done
