# C258 published candidate

[PR #3220](https://github.com/bitwisecook/tcl-lsp/pull/3220) publishes `6e3ebdce09d91949503d70c2cf6fd3a1e345c4e3` and contains `rust` `db753102c6b9540714e45bca75ae9c82847bd536`. Incoming compiler and gate paths leave the C258 source unchanged. Under Q05.5 the local checks were run on `31925b51664b072fed8d958f7b0433fc45cf5ed5`. [Incoming paths](c258-publish-incoming.paths)

Both release gates passed with all 30 smoke tests and 393 command backings. The full TclVM and shared owner test run passed 2,004 tests. Standalone passed 1,040. The rebuilt diagnostic binary ran with `--require-fresh` and reported zero diagnostics. [Rust gate](rust-check-31925b516.log) [Smoke gate](prep-pr-31925b516.log) [TclVM and shared suite](owner-workspace-31925b516.log) [Standalone suite](owner-standalone-31925b516.log) [Fresh CLI](replay-cli-diagnostics.log)

The [pinned replay](../README.md) includes 130 exact stdout, stderr and status comparisons and 20 expected legacy option refusals across Tcl 8.4.20 through 9.1.0. Review and [required CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50660643688) run on the published SHA. Replay from a clean build of the merge after the earlier runtime PRs have merged and been verified.

The published head `6e3ebdce0` passed all eight required CI checks and exact review. There are no open review threads. It is ready when its final turn in Q10.6 opens. Sync to the then-current base and run the clean merged replay after merging. [Required checks](ci-6e3ebdce0.tsv) [Exact review](pr-3220-review-6e3ebdce0.json) [GitHub thread state](pr-3220-readiness-6e3ebdce0.json)
