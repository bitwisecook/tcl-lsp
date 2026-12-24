S=/tmp/claude-0/s/686306925273/scratchpad; B=$1; M=$2; cd /home/user/wt3271; source scripts/dev/agent-build-env.sh
cargo build --profile ci -p tcl-cli --bin tcl 2>&1 | grep -E "^error|Finished"; cp target/ci/tcl $S/bin/$B
(cd /home/user/wtm && git checkout -q --detach origin/rust && cargo build --profile ci -p tcl-cli --bin tcl 2>&1 | grep -E "^error|Finished"; cp target/ci/tcl $S/bin/$M)
make rust-check > $S/rc71.log 2>&1; echo "rust-check $?"
make prep-pr > $S/pp71.log 2>&1; echo "prep-pr $?"; git status --short | head; df -h / | tail -1
cd $S; for d in n71 a71 rep old mx r3235; do t=8.4,8.5,8.6,9.0,9.1; g=--generic; [ $d = mx -o $d = n71 -o $d = a71 ] && { t=8.6; g=; }; echo "=== $d"
 python3 batch.py $S/bin/$M $S/$d-$M.json $S/$d --tcl $t $g 2>&1 | grep -E '^[0-9]+ /'
 python3 batch.py $S/bin/$B $S/$d-$B.json $S/$d --tcl $t $g --base $S/$d-$M.json 2>&1 | grep -E '^[0-9]+ /|WORSE'
 python3 batch.py $S/bin/$B $S/$d-$B.json $S/$d --tcl $t $g --base $S/$d-j1.json 2>&1 | grep WORSE; done
cd /home/user/wt3271/rust; cargo test --profile ci -p tcl-compiler -p tcl-lsp-core -p tcl-registry --no-fail-fast > $S/s71.log 2>&1; echo "suites $?"
cargo test --profile ci -p tcl-cli --no-fail-fast > $S/s71b.log 2>&1; echo "cli $?"
grep -hE "\.\.\. FAILED" $S/s71.log $S/s71b.log
