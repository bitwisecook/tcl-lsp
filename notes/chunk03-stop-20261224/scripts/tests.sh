# tests.sh <tree> <tag> <binary> <replay dirs…>
S=/tmp/claude-0/s/054335200927/scratchpad; T=$1; tag=$2; bin=$3; H=$(git -C $T rev-parse HEAD)
f=$(df --output=avail -BG /home | tail -1 | tr -dc 0-9); [ $f -ge 5 ] || { echo "STOP ${f}G"; exit 3; }
bash $S/part1.sh $T $tag $bin; shift 3
for d in "$@"; do python3 $S/replay.py $S/$bin $S/$d $S/$d-$tag.jsonl > $S/log/r-$tag-$d.log; echo "$d $(head -1 $S/log/r-$tag-$d.log)"; done
[ "$(git -C $T rev-parse HEAD)" = "$H" ] || echo HEAD MOVED; exit 0
