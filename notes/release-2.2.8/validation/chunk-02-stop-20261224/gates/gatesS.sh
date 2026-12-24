S=/tmp/claude-0/s/942047436202/scratchpad; F='^test .*FAILED|panicked|^test result: F|^error'
cd $S/wt3295; unset CARGO_TARGET_DIR; source scripts/dev/agent-build-env.sh >/dev/null
echo "== 3295 $(git rev-parse --short=10 HEAD)"
(time make rust-check) > $S/rust-check-3295.log 2>&1; echo rust-check=$?
cargo test --no-fail-fast -p tcl-cli --test value_transfers_cli_opt --test miscompile_cli_opt --test miscompile_cli_structure 2>&1 | grep -E "$F|^test result" -A3; echo cli=${PIPESTATUS[0]}
cp target/debug/tcl $S/ei/tclR
cargo test --no-fail-fast -p tcl-compiler 2>&1 | grep -E "$F" -A5; echo compiler=${PIPESTATUS[0]}
git status --short
