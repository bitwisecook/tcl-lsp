S=/tmp/claude-0/s/431848719114/scratchpad; cd /home/user/w2545; source scripts/dev/agent-build-env.sh; export LC_ALL=C.UTF-8
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_TEST_OPT_LEVEL=1
git rev-parse --short=9 HEAD
cargo build --locked -p tcl-cli 2>&1 | grep -E '^error|Finished'; cp target/debug/tcl $S/bin/tcl-3355
python3 $S/ei.py tcl-3355 8.4,8.5,8.6,9.0,9.1 2>&1 | tail -8
python3 $S/suite.py $S/st3355b tcl-compiler tcl-cli tcl-registry
unset CARGO_PROFILE_DEV_DEBUG CARGO_PROFILE_TEST_DEBUG CARGO_PROFILE_DEV_OPT_LEVEL CARGO_PROFILE_TEST_OPT_LEVEL
make rust-check > $S/rc3355b.log 2>&1; echo "rust-check $?"; make rust-deny > $S/deny3355b.log 2>&1; echo "deny $?"
git status --short | head; df -h / | tail -1
