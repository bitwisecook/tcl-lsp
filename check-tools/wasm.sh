#!/bin/bash
# wasm.sh SHA OUT : CI's wasm-real-link steps on one head, in the build worktree with its own target folder
cd /home/user/build || exit 1; O=/home/user/out/$2; mkdir -p $O; git checkout -q --detach $1 && scripts/dev/sync-bigip-control-rs.sh >/dev/null 2>&1; ln -sfn /home/user/tcl-lsp/tmp tmp
export TCL_REQUIRE_WASM_LINK=1 CARGO_TARGET_DIR=/home/user/target-wasm CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 RUSTC_WRAPPER= WASI_SDK_PATH=/opt/wasi-sdk
s(){ n=$1; shift; b=$(date +%s); "$@" > $O/wasm-$n.txt 2>&1; echo "== $n rc $? $(($(date +%s)-b))s $(grep -h '^test result' $O/wasm-$n.txt | awk '{p+=$4;f+=$6;i+=$8}END{print "passed",p,"failed",f,"ignored",i}')"; }
s engine cargo test -p tcl-engine-wasm --no-fail-fast
s ext make check-c-extension-wasm
s link cargo test -p tcl-compiler --test wasm_real_link --test wasm_tiers -- --test-threads=1
s server cargo check -p tcl-lsp-server --lib --target wasm32-wasip1
echo WASMDONE
