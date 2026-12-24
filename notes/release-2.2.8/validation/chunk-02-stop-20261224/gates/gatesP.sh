S=/tmp/claude-0/s/942047436202/scratchpad; F='^test .*FAILED|panicked|^test result: F|^error'
cd $S/wt3358; unset CARGO_TARGET_DIR; source scripts/dev/agent-build-env.sh >/dev/null
echo "== 3358 $(git rev-parse --short=10 HEAD)"
(time make rust-check) > $S/rust-check-3358.log 2>&1; echo rust-check=$?
cargo test -p tcl-cli --test cli -- irules 2>&1 | grep -E "$F|^test result" -A5
cp target/debug/tcl $S/ei/tclW
cargo test -p tcl-compiler 2>&1 | grep -E "$F" -A5; echo compiler=${PIPESTATUS[0]}
cargo test -p tcl-cli 2>&1 | grep -E "$F" -A5; echo cli=${PIPESTATUS[0]}
git status --short
