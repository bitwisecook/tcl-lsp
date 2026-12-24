# g.sh WORKTREE TAG TESTS PACKAGES
S=/tmp/claude-0/s/431848719114/scratchpad; cd /home/user/$1; source scripts/dev/agent-build-env.sh; export LC_ALL=C.UTF-8
Q="CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_TEST_OPT_LEVEL=1"
git rev-parse --short=9 HEAD
cargo clippy --workspace --all-targets --keep-going -- -D warnings -A clippy::assert_is_empty > $S/cl$2.log 2>&1; echo "clippy $?"; grep -E '^(error|warning)|-->' $S/cl$2.log | head -20
env $Q cargo build --locked -p tcl-cli 2>&1 | grep -E '^error|Finished'; cp target/debug/tcl $S/bin/tcl-$2
for t in $3; do env $Q cargo test --locked -p tcl-cli --test $t > $S/t$2.$t.log 2>&1; echo "$t $?"; grep -E '^test result|FAILED|^error' $S/t$2.$t.log; done
env $Q python3 $S/suite.py $S/st$2 $4
make rust-check > $S/rc$2.log 2>&1; echo "rust-check $?"
make prep-pr > $S/pp$2.log 2>&1; echo "prep-pr $?"; git status --short | head; df -h / | tail -1
