S=/tmp/claude-0/s/409314351984/scratchpad; L=$S/gates; cd /home/user/w3006; . $S/env.sh
echo "head $(git rev-parse --short HEAD) $(date -u +%H:%MZ)"
make rust-check > $L/top-rust-check.log 2>&1; r=$?; echo "rust-check exit $r $(date -u +%H:%MZ)"; [ $r = 0 ] || grep -E '^error|xtask.*fail|stale' -A9 $L/top-rust-check.log | head -n 30
cargo build -p tcl-cli 2>&1 | grep -E '^error' -A5; cp target/debug/tcl $S/m/tcl-top1
V=8.4,8.5,8.6,9.0,9.1; P=full,standard,aggressive,readability
for t in id cc tr nx tw ch run; do echo "$t $(python3 $S/m/$t.py $S/m/tcl-top1 $P $V | tail -n 1)"; done; echo "F $(ONLY=F python3 $S/m/dn.py $S/m/tcl-top1 $P $V | tail -n 1)"
for c in tcl-registry tcl-compiler tcl-cli; do cargo test --no-fail-fast -p $c > $L/top-$c.log 2>&1; echo "$c exit $? $(grep -hE '^test result' $L/top-$c.log | awk '{p+=$4;f+=$6}END{print p+0" passed "f+0" failed"}') $(date -u +%H:%MZ)"; grep -hE '^test .*\.\.\. FAILED|No space|Bus error' $L/top-$c.log | head -n 8; done
