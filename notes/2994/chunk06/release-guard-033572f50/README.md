# C240 on the final release-queue baseline

The clean detached checkout at `033572f50c298ed5e0fb90f63aa8b43221aa874e` (merged #3220) was built into an empty per-worktree target. `make ensure-bigip-control-rs` installed the pinned local sources before `cargo build --locked -p tcl-cli -p tcl-lsp-server`. The worktree was clean before and after compilation.

The existing [C240 replay](../replay/run-products.py) passed all 50 CLI profile comparisons and 42 LSP diagnostics, hover and completion checks with `tcl_probe.py --require-fresh`. The [active namespace teardown](../replay/run-teardown-control.py) and [class replacement](../replay/run-replacement-control.py) controls both matched pinned Tcl, fresh CLI and settled LSP on Tcl 8.6.18, 9.0.5 and 9.1.0. Together these checks cover the original namespace-path case and the lifetime controls retained on the final runtime merge before #3205. [Products](products.json.gz) · [Active namespace](active-namespace.json.gz) · [Class replacement](class-replacement.json.gz)

| Fresh product | SHA-256 |
| --- | --- |
| `tcl` | `c56ccaf28f54704e5ee7387ed16ab989fbb576c76dde62dd294e4cb435d0e132` |
| `tcl-lsp-server` | `3e05394d53b5ecabdcc9eacb23400e554e71d5366b87484601953b72f47a27da` |
