#!/usr/bin/env bash
set -u
L=/tmp/claude-0/s/453848410557/scratchpad/logs
cd /home/user/tcl-lsp && source scripts/dev/agent-build-env.sh >/dev/null
export TCL_TOMMATH_DIR=/home/user/tcl-lsp/tmp/tcl9.0.5/libtommath LANG=C.UTF-8 LC_ALL=C.UTF-8
step() { local name=$1; shift; echo "== $name: $*"; ( time "$@" ) > $L/g2344-$name.log 2>&1; local rc=$?; echo "== $name exit=$rc"; return $rc; }
step syntax cargo test --locked -p tcl-syntax || exit 1
step runtime-full bash -c 'cd runtime/rust && cargo test --locked --features engine' || exit 1
step runtime-parity bash -c 'cd runtime/rust && TCL_LSP_REQUIRE_TCLSH=1 cargo test --locked --features engine --test tclsh_parity' || exit 1
step engine-wasm env TCL_REQUIRE_WASM_LINK=1 cargo test --locked -p tcl-engine-wasm || exit 1
step command-backing cargo xtask command-backing --check || exit 1
step rust-check make rust-check || exit 1
step prep-pr make prep-pr || exit 1
echo ALL-GATES-OK
