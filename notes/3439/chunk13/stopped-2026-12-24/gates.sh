# gates.sh WORKTREE TAG
cd $1; source scripts/dev/agent-build-env.sh; export LC_ALL=C.UTF-8 CARGO_PROFILE_DEV_DEBUG=0; rm -f /tmp/rust-check-$2.log /tmp/prep-pr-$2.log
make rust-check > /tmp/rust-check-$2.log 2>&1; r=$?; echo "EXIT $r" >> /tmp/rust-check-$2.log; [ $r = 0 ] || exit
make prep-pr > /tmp/prep-pr-$2.log 2>&1; echo "EXIT $?" >> /tmp/prep-pr-$2.log
