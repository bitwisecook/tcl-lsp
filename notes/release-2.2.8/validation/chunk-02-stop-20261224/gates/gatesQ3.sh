S=/tmp/claude-0/s/942047436202/scratchpad
cd $S/wt3372; unset CARGO_TARGET_DIR; source scripts/dev/agent-build-env.sh >/dev/null
echo "== 3372 $(git rev-parse --short=10 HEAD)"
a=(); for t in $(ls rust/tcl-cli/tests/*.rs | xargs -n1 basename | sed 's/\.rs//' | sort); do a+=(--test $t); done
cargo test --no-fail-fast -p tcl-cli --lib "${a[@]}" 2>&1 | grep --line-buffered -E '^     Running|^test .*FAILED|panicked|^test result|^error'; echo cli=${PIPESTATUS[0]}
