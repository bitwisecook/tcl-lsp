# rc.sh <tree> <tag>: rust-check only, on the head of <tree>
S=/tmp/claude-0/s/054335200927/scratchpad; W=/home/user/wt-3229; H=$(git -C $1 rev-parse HEAD)
git -C $W status -s | head; git -C $W checkout -q --detach $H; cd $W; echo "rust-check on $(git rev-parse HEAD) $(git status -s | wc -l) dirty"
source scripts/dev/agent-build-env.sh; make rust-check > $S/log/rust-check-$2.log 2>&1; echo "exit $?" | tee -a $S/log/rust-check-$2.log; grep -nE '^error|is stale|\*\*\*' $S/log/rust-check-$2.log; exit 0
