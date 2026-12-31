cd /home/user/wpr10; source scripts/dev/agent-build-env.sh >/dev/null; unset CARGO_TARGET_DIR
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_DEV_DEBUG=0 cargo build -p tcl-lsp-server 2>&1 | grep -E "^(error|warning)|Finished" -A7
