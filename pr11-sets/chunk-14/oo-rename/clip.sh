cd /home/user/w3409; source scripts/dev/agent-build-env.sh >/dev/null; unset CARGO_TARGET_DIR
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_DEV_DEBUG=0
cargo clippy -j2 -p tcl-registry -p tcl-compiler -p tcl-lsp-core -p tcl-lsp-server -- -D warnings 2>&1 | grep -vE "Compiling|Checking" ; cargo fmt --all -- --check | head -20; echo DONE
