# Issue 2398 closure

`2a87e7011c82ec2c09fd2df4b59b036b00e27509` is the sole reviewed source commit. [Review](https://github.com/bitwisecook/tcl-lsp/pull/2775#issuecomment-7520907719) completed with no findings. [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/48086466997) completed successfully. The PR rollup contained 32 passing checks and 17 skipped checks. See [replay and editor reuse receipts](memo-reuse.md) for the exact repro and the local suite and gate results.

With rust at `feebc6143` after #2776, a local merge of the reviewed head produced tree `159723577e897ffef7708f9b9bb384903e2d61b4`. On that tree, the full LSP database suite passed 147 tests with five existing ignores. Four CLI controls passed, including the exact #2398 report and C117. The native build matched all [60 original and optimised comparisons](combined-replay.json), and all four [CLI](combined-diag.json) and settled LSP probes for [Tcl 8.6](combined-lsp-8.6.json) and [Tcl 9.0](combined-lsp-9.0.json) retained W113 at the expected position.

```sh
source /workspace/tcl-lsp-audit-tools/session-env.sh
cargo test -p tcl-lsp-db
cargo test -p tcl-cli --test value_transfers_cli opt_preserves_
cargo build -p tcl-cli -p tcl-lsp-server
python3 /workspace/tcl-lsp-audit-tracker/notes/2398/session/replay.py "$PWD" "$TCL_LSP_TCL_BIN_DIR"
```

Before merging, rust advanced to `782eb32bc` through #2777. The combined-tree diff against the tested tree contains only #2777's package command changes, its tests and documentation. The audited compiler, registry, CLI and LSP files are identical to the combined test tree. Git produced the same expected merge tree `814950ac910f4974f6feaa8ea7701dab940e9063` as the merge result.

[PR #2775](https://github.com/bitwisecook/tcl-lsp/pull/2775) merged as `c509f3bf81d6920287d11b2f8ccd5ffbcac03415`. After fetching rust, `git merge-base --is-ancestor` succeeded for both the reviewed SHA and the merge commit. [Issue #2398](https://github.com/bitwisecook/tcl-lsp/issues/2398) is closed as completed with `bug` and `compiler`. See the [GitHub closure state](issue-closed.json).
