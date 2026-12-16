# Array element alias review

The [first PR review](https://github.com/bitwisecook/tcl-lsp/pull/3068#discussion_r4951988498) identified a missing physical entry in the standalone runtime when an `upvar` points to an undefined array element. The extended lifecycle control at `38f27d1f4` reproduces it on both a procedure-local array and a namespace array. It also exposes TclVM retaining the physical entry after the last alias dies. Native Tcl invalidates searches immediately on insertion, counts the undefined physical entry while either alias lives, and removes it when the last alias goes away. A new alias to the collected key invalidates the next search again.

The first PR head `79723bea8` produced these differences against pinned Tcl 8.6.18. [Standalone](standalone-red.diff) · [TclVM](tclvm-red.diff)

Fresh candidate commit `575c5adccbd380744fc3dad374263251db4e8652` matches all 96 engine comparisons against the same eight Tcl references, including both original controls and the expanded file/stdin lifecycle regression. It covers alias relinking and an element trace whose registration outlives the alias. The native runs use both procedure-local and namespace arrays. [Engine replay](replay.json) · [Fresh CLI](cli.json) · [Settled LSP search](lsp-search.json) · [Settled LSP statistics](lsp-statistics.json)

The release-sensitive distinction between directly unsetting an element and unsetting through an alias remains in #3013. The broader stale-link, scalar-target and undefined unset callback cases also stay with that issue.

Both `make prep-pr` and `make rust-check` passed on `575c5adcc` before it was pushed to the PR. The checks ran all 30 smoke tests and confirmed WASM command backing for all 393 registry commands. [Review response](https://github.com/bitwisecook/tcl-lsp/pull/3068#discussion_r4952275552)

After the push, `make runtime-rust-test` passed all 1,061 standalone tests. The TclVM `tclsh_parity_e2e` and `cmd_collections_e2e` targets passed 71 tests, including the checked-in native transcript verification. [Exact-head CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49890411651)
