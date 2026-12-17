#!/usr/bin/env bash
set -e -o pipefail
export PATH="/opt/homebrew/opt/make/libexec/gnubin:$PATH"
export GIT_CONFIG_COUNT=3 GIT_CONFIG_KEY_0=url.https://github.com/.insteadOf GIT_CONFIG_VALUE_0=git@github.com: GIT_CONFIG_KEY_1=credential.helper GIT_CONFIG_VALUE_1='' GIT_CONFIG_KEY_2=credential.helper GIT_CONFIG_VALUE_2='!gh auth git-credential' GIT_TERMINAL_PROMPT=0
export TCL_TOMMATH_DIR=/Users/jimd/.codex/worktrees/chunk02-3098/tcl-lsp/tmp/tcl9.0.5/libtommath
source scripts/dev/agent-build-env.sh
test "$(git rev-parse HEAD)" = "$1"
test -z "$(git status --porcelain --untracked-files=no)"
test ! -e "$CARGO_TARGET_DIR/debug/tcl"
test ! -e "$CARGO_TARGET_DIR/debug/tcl-lsp-server"
make ensure-bigip-control-rs
cargo build --locked -p tcl-cli -p tcl-lsp-server
shasum -a 256 "$CARGO_TARGET_DIR/debug/tcl" "$CARGO_TARGET_DIR/debug/tcl-lsp-server" > /tmp/tcl02-3130-merge-binary-hashes.txt
git rev-parse HEAD
