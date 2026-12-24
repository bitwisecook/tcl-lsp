S=/tmp/claude-0/s/054335200927/scratchpad; T=/home/user/merged-3277; export PATH=/root/.local/bin:$PATH
bash /home/user/merged-3277/scripts/dev/sync-bigip-control-rs.sh >/dev/null 2>&1; rm -rf -- /home/user/merged-3277/target
bash $S/ci.sh $T $S/log/merged-3300.log build --locked --profile ci -p tcl-cli; grep -q "^exit 0" $S/log/merged-3300.log || { echo BUILD FAILED; tail -5 $S/log/merged-3300.log; exit 1; }
cp $T/target/ci/tcl $S/ci-m00; cd $T
for d in q qe qo qb h k l both; do python3 $S/replay.py $S/ci-m00 $S/$d $S/$d-m00.jsonl > $S/log/replay-m00-$d.log 2>&1; echo "$d $(head -1 $S/log/replay-m00-$d.log)"; done
for d in h k l both; do python3 $S/cmp.py $S/$d-m77.jsonl $S/$d-m00.jsonl | tail -1; done; echo finished
