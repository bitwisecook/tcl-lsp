# suite.sh WORKTREE LOG : build once, then run
cd $1; source scripts/dev/agent-build-env.sh; export LC_ALL=C.UTF-8 CARGO_TARGET_DIR=$PWD/target/opt1 CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
cargo test -p tcl-syntax -p tcl-lexer -p tcl-compiler -p tcl-vm -p tcl-vm-cli --no-fail-fast > $2 2>&1; echo EXIT $? >> $2
