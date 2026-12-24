S=/tmp/claude-0/s/686306925273/scratchpad; B=$1; cd /home/user/wt3272; source scripts/dev/agent-build-env.sh
cargo build --profile ci -p tcl-cli --bin tcl 2>&1 | grep -E "^error|Finished"; cp target/ci/tcl $S/bin/$B
make rust-check > $S/rc72.log 2>&1; echo "rust-check $?"; grep -E "^error" -A6 $S/rc72.log | head -30
make prep-pr > $S/pp72.log 2>&1; echo "prep-pr $?"; git status --short | head
cd $S; for d in n71 a71 rep old mx r3235; do t=8.4,8.5,8.6,9.0,9.1; g=--generic; [ $d = mx -o $d = n71 -o $d = a71 ] && { t=8.6; g=; }; echo "=== $d"; python3 batch.py $S/bin/$B $S/$d-$B.json $S/$d --tcl $t $g --base $S/$d-j1.json 2>&1 | grep -E '^[0-9]+ /|WORSE'; done
cd $S/n72; for d in p p2 p3 p4 p5; do echo "=== $d 9.0"; python3 ../batch.py $S/bin/j1 $d-j1-90.json $d --tcl 9.0 >/dev/null; python3 ../batch.py $S/bin/$B $d-$B-90.json $d --tcl 9.0 --base $d-j1-90.json 2>&1 | grep -E '^[0-9]+ /|WORSE'; done
cd /home/user/wt3272/rust; cargo test --profile ci -p tcl-compiler -p tcl-lsp-core -p tcl-registry --no-fail-fast > $S/s72.log 2>&1; echo "suites $?"
cargo test --profile ci -p tcl-cli --no-fail-fast > $S/s72b.log 2>&1; echo "cli $?"
grep -hE "\.\.\. FAILED|^warning" $S/s72.log $S/s72b.log
