# gate1.sh <tree> <tag>
S=/tmp/claude-0/s/054335200927/scratchpad; W=/home/user/wt-3229; H=$(git -C $1 rev-parse HEAD)
git -C $W checkout -q --detach $H; bash $W/scripts/dev/sync-bigip-control-rs.sh >/dev/null 2>&1; echo "gates on $(git -C $W rev-parse HEAD) $(git -C $W status -s | wc -l) dirty"
bash $S/gates.sh $W $2; for l in rust-check prep-pr; do echo "$l $(tail -n1 $S/log/$l-$2.log)"; done; exit 0
