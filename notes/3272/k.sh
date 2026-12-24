S=/tmp/claude-0/s/686306925273/scratchpad; cd /home/user/wt3272; source scripts/dev/agent-build-env.sh >/dev/null 2>&1; set -e
cargo fmt --all; cargo build --profile ci -p tcl-cli --bin tcl 2>&1 | grep -E "^(warning|error)|-->|Finished"; cp target/ci/tcl $S/bin/$1
cd $S/n72; python3 ../batch.py $S/bin/$1 $1.json p --tcl 8.6 --base j1.json 2>&1 | cut -c1-900; for n in 2 3 4 5; do python3 ../batch.py $S/bin/$1 $n$1.json p$n --tcl 8.6 --base ${n}j1.json | cut -c1-900; done; cd $S; python3 corpus.py $S/bin/$1 corpus-$1.json corpus-j1.json > corpus-$1.txt 2>&1; head -c 6000 corpus-$1.txt
