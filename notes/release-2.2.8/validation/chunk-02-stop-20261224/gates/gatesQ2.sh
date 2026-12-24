S=/tmp/claude-0/s/942047436202/scratchpad; F='^test .*FAILED|panicked|^test result: F|^error'
cd $S/wt3372; unset CARGO_TARGET_DIR; source scripts/dev/agent-build-env.sh >/dev/null
cargo fmt --all
(time make rust-check) > $S/rust-check-3372.log 2>&1; echo rust-check=$?; grep -E '^error|Error [0-9]' $S/rust-check-3372.log | head -5
cargo test -p tcl-cli --test value_transfers_cli_opt -- 3372 2>&1 | grep -E "$F|^test result" -A9
cp target/debug/tcl $S/ei/tclY
cargo test --no-fail-fast -p tcl-syntax -p tcl-compiler 2>&1 | grep -E "$F" -A5; echo compiler=${PIPESTATUS[0]}
git status --short
