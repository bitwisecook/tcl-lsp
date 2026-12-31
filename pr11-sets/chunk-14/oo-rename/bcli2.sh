cd /home/user/w3409; source scripts/dev/agent-build-env.sh >/dev/null; unset CARGO_TARGET_DIR
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_DEV_DEBUG=0
git apply -R /tmp/oo/refs.patch || exit 1
cargo build -p tcl-cli 2>&1 | tail -1; cp target/debug/tcl /tmp/sh/tcl-norefs; git apply /tmp/oo/refs.patch; echo RESTORED
cd /tmp/oo; python3 tdiag.py /tmp/sh/tcl-norefs d0.txt 4; python3 tdiag.py /tmp/sh/tcl-refs d1.txt 4; echo ALLDONE
