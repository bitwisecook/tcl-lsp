# C234 merged replay

The clean detached build is at `c9321c73125877939019e153060263adb752260f`. [PR #3050](https://github.com/bitwisecook/tcl-lsp/pull/3050) passed all eight exact-head checks and review.

Both runtime binaries match the 24 original supporting-release executions and refuse the option on Tcl 8.4 and 8.5 with their existing option lists. The six review controls match all 60 executions against Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The child background-event control matches all ten executions on the same pins. The fresh Tcl 9.0 CLI probe reports zero diagnostics and one suppressed optimiser entry.

[Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/3027#issuecomment-7784182026) [Original control](replay-original-controls.log) [Review matrix](replay-review-completions.json) [Child event matrix](replay-child-background.json) [Fresh CLI](replay-cli-diagnostics.log) [Product hashes](replay-products.sha256)
