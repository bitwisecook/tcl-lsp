#!/usr/bin/env bash
# build-2172.sh TAG — build standalone run_script, the engine WASM runtime, tcl and tclvm in the main checkout; copy them out as *-TAG.
set -eu
tag=$1
S=/tmp/claude-0/s/453848410557/scratchpad
cd /home/user/tcl-lsp
source scripts/dev/agent-build-env.sh >/dev/null
export TCL_TOMMATH_DIR=$PWD/tmp/tcl9.0.5/libtommath
(cd runtime/rust && cargo build --locked --features engine --example run_script --tests)
(cd runtime/rust && WASI_SDK_PATH=/opt/wasi-sdk RUSTFLAGS="-C link-arg=--global-base=2097152" \
  cargo build --locked --features engine --target wasm32-wasip1 --target-dir target/wasm-rt-engine)
cargo build --locked -p tcl-cli --bin tcl -p tcl-vm-cli --bin tclvm
cp $CARGO_TARGET_DIR/debug/examples/run_script $S/run_script-$tag
cp runtime/rust/target/wasm-rt-engine/wasm32-wasip1/debug/tcl_runtime.wasm $S/tcl_runtime-engine-$tag.wasm
cp $CARGO_TARGET_DIR/debug/tclvm $S/tclvm-$tag
sha256sum $S/run_script-$tag $S/tcl_runtime-engine-$tag.wasm $S/tclvm-$tag $CARGO_TARGET_DIR/debug/tcl
echo BUILD-OK
