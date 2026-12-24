S=/tmp/claude-0/s/942047436202/scratchpad
while pgrep -f tmp/gatesR.sh >/dev/null; do sleep 20; done
cd $S/wt3295; unset CARGO_TARGET_DIR; source scripts/dev/agent-build-env.sh >/dev/null
echo "== 3295 $(git rev-parse --short=10 HEAD)"
cargo test --no-fail-fast -p tcl-cli 2>&1 | grep -E '^     Running|^test .*FAILED|panicked|^test result|^error' -A2; echo cli=${PIPESTATUS[0]}
