cd /tmp/claude-0/s/942047436202/scratchpad/wt3269; source scripts/dev/agent-build-env.sh >/dev/null; unset CARGO_TARGET_DIR
cargo build --profile ci -p tcl-cli -p tcl-lsp-server > ../wt3269.log 2>&1; echo build=$?; tail -2 ../wt3269.log
ls -la target/ci/tcl target/ci/tcl-lsp-server*
