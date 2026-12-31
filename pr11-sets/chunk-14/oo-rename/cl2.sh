cd /home/user/wpr10; source scripts/dev/agent-build-env.sh >/dev/null; unset CARGO_TARGET_DIR
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_OPT_LEVEL=1 CARGO_PROFILE_TEST_DEBUG=0
nice cargo clippy -p tcl-registry -p tcl-compiler -p tcl-lsp-core -p tcl-lsp-server -- -D warnings -A clippy::match_wildcard_for_single_variants 2>&1 | grep -vE "Compiling|Checking" ; echo CLIPDONE
nice cargo test -p tcl-registry --lib 2>&1 | grep -E "^error|FAILED|panicked|test result" -A6
nice cargo test -p tcl-lsp-server --lib 2>&1 | grep -E "^error|FAILED|panicked|test result" -A6
nice cargo test -p tcl-compiler --lib 2>&1 | grep -E "^error|FAILED|panicked|test result" -A6
echo DONE
