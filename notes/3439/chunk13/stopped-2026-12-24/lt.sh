S=$1; cd /home/user/tcl-lsp-loop; source scripts/dev/agent-build-env.sh; export LC_ALL=C.UTF-8 CARGO_TARGET_DIR=$PWD/target/opt1 CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
cargo test -p tcl-cli --no-fail-fast --test cli --test miscompile_cli_opt > $S/lt.log 2>&1; echo EXIT $? >> $S/lt.log
