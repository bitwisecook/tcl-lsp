S=$1; cd /home/user/tcl-lsp-84; source scripts/dev/agent-build-env.sh; export LC_ALL=C.UTF-8 CARGO_PROFILE_DEV_DEBUG=0
make rust-check > /tmp/rust-check-comb3.log 2>&1; echo "rust-check $?"
export CARGO_TARGET_DIR=$PWD/target/opt1 CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_TEST_DEBUG=0
cargo test -p tcl-syntax -p tcl-vm -p tcl-vm-cli -p tcl-compiler --no-fail-fast > $S/suitecomb3.log 2>&1; echo "tests $? ok=$(grep -c '^test result: ok' $S/suitecomb3.log)"; grep '\.\.\. FAILED\|panicked\|^error' $S/suitecomb3.log | head
cp target/opt1/debug/tclvm $S/bin/tclvm-comb3; VM=$S/bin/tclvm-comb3 python3 $S/run.py $S/cases | tail -1
mkdir -p $S/rcomb3; python3 $S/replay.py $S/bin/tclvm-comb3 $S/rcomb3 3332 3353 3376 3377 3378 3379 3387 | tail -1; df -h /home | tail -1
