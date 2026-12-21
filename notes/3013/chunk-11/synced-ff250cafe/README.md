# Eligible-base #3213 replay

PR #3213 publishes `ff250cafe815792f3f75590eab2db88fbc75b80f`, an ordinary
merge from `af1726ba0` onto `033572f50`. The sync preserves the signed
changed-line counts across all 15 paths. Independent read-only review
found no integration issues with the landed alias, package, regexp,
cancellation or dict changes.

`make rust-check` and `make prep-pr` both passed on the exact candidate,
including all 393 command backings and 30 targeted smoke tests. The
worktree was clean. [Required CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50849043790) ·
[Exact review request](https://github.com/bitwisecook/tcl-lsp/pull/3213#issuecomment-7919447716)

Fresh TclVM and standalone builds matched all 32 linked-cell and 16
TclOO oracle comparisons. The five freshness-checked CLI runs reproduced
the published head’s fixture diagnostics and all five native oracles
completed successfully. The focused alias LSP replay settled with zero
diagnostics. [Linked cells](linked.json) · [TclOO](tcloo.json) ·
[CLI](cli.json) · [LSP](lsp.json) · [Product digests](products.sha256)
