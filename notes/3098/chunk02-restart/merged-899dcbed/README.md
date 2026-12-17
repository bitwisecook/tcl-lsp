# #3098 merged replay

PR #3112 merged as `899dcbed1831c11d7e0ee4668fe3a9fb92eed057`. A clean detached worktree at the merge used its own Cargo target. Both product binaries were rebuilt with `cargo build --locked -p tcl-cli -p tcl-lsp-server`.

`exact-product.tsv` contains 25 clean CLI and settled LSP pairs for the five C279 fixtures across five profiles. All five exact fixture spellings produce no W210. `3088-product.tsv` contains all 45 preserved archived W210 pairs. The product probes required freshness. CLI includes suppressed rows and settled LSP reports its zero-based anchors.

`native.json` records patchlevel, stdout, stderr and status for 70 executions. The 25 C279 cases print `1` and exit 0. The 45 archived controls report the expected absent read.

[Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/3098#issuecomment-7817303529)
