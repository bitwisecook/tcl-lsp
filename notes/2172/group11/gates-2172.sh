#!/usr/bin/env bash
set -u
L=/tmp/claude-0/s/453848410557/scratchpad/logs
cd /home/user/tcl-lsp && source scripts/dev/agent-build-env.sh >/dev/null
export TCL_TOMMATH_DIR=/home/user/tcl-lsp/tmp/tcl9.0.5/libtommath LANG=C.UTF-8 LC_ALL=C.UTF-8
step() { local name=$1; shift; echo "== $name: $*"; ( time "$@" ) > $L/g2172-$name.log 2>&1; local rc=$?; echo "== $name exit=$rc"; return $rc; }
step lexer cargo test --locked -p tcl-lexer || exit 1
step dialect cargo test --locked -p tcl-dialect || exit 1
step registry cargo test --locked -p tcl-registry || exit 1
step compiler cargo test --locked -p tcl-compiler || exit 1
step vm-parity env TCL_LSP_REQUIRE_TCLSH=1 cargo test --locked -p tcl-vm --test tclsh_parity_e2e || exit 1
step vm-full cargo test --locked -p tcl-vm || exit 1
step runtime-full bash -c 'cd runtime/rust && TCL_LSP_REQUIRE_TCLSH=1 cargo test --locked --features engine' || exit 1
step command-backing cargo xtask command-backing --check || exit 1
step rust-check make rust-check || exit 1
step prep-pr make prep-pr || exit 1
echo ALL-GATES-OK
