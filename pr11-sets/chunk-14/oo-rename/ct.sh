cd /home/user/w3409; source scripts/dev/agent-build-env.sh >/dev/null; unset CARGO_TARGET_DIR
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_OPT_LEVEL=1 CARGO_PROFILE_TEST_DEBUG=0
cargo test -p tcl-lsp-core "$@" 2>&1 | grep -E "^(error|warning)|^test .*FAILED|panicked|test result|Running" -A9
echo DONE
