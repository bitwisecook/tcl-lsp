cd /home/user/w3409; source scripts/dev/agent-build-env.sh >/dev/null; unset CARGO_TARGET_DIR
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_DEV_DEBUG=0
git diff -- rust/tcl-compiler > /tmp/oo/refs.patch
cargo build -p tcl-cli 2>&1 | tail -1; cp target/debug/tcl /tmp/sh/tcl-new
