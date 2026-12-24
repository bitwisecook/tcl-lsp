S=/tmp/claude-0/s/942047436202/scratchpad; cd $S/wt3358; unset CARGO_TARGET_DIR; source scripts/dev/agent-build-env.sh >/dev/null
echo "== 3358 $(git rev-parse --short=10 HEAD)"
a=(); for t in pkg_verbs rebound_builtin_variables_cli_opt regex_correctness report sarif script_reads_cli_opt spec_verbs target_source_reads_cli tcltest_corpus_cli top_level_identity_cli uri_accessors value_transfers_cli_diag value_transfers_cli_witnesses value_transfers_cli_opt; do a+=(--test $t); done
cargo test --no-fail-fast -p tcl-cli "${a[@]}" 2>&1 | grep --line-buffered -E '^     Running|^test .*FAILED|panicked|^test result|^error' | cut -c1-150; echo cli=${PIPESTATUS[0]}
