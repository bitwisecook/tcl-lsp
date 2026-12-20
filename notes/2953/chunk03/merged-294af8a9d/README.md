# Clean merged C221 replay

[PR #3217](https://github.com/bitwisecook/tcl-lsp/pull/3217) merged normally into `rust` at `294af8a9d6db35e4033171b8db935f4b7c9775ea`. The exact PR head `25a0af5af` had eight passing required checks, clean code review, three resolved threads and both local gates. Its tree matches the merge tree.

The CLI and LSP came from `cargo build --locked -p tcl-cli -p tcl-lsp-server --bin tcl --bin tcl-lsp-server` in a new detached worktree on the merge, with its own Cargo target directory. The [portable workspace replay](../../../release-2.2.8/c221/workspace-replay.py) matched 45 native runs and 90 fresh CLI and settled LSP diagnostic checks. The exact pinned Tcl patches were 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The ordinary two-file workspace retained W220, while rebound, relative and inherited entries withheld it. The trailing command-spelling control additionally matched all ten fresh CLI and settled LSP expectations.

The [rewrite runner](../../../3198/chunk03/replay.py) matched all 225 comparisons across five profiles and five Tcl versions. The nine fixtures were the six absolute/relative C221 cases, two sourced-tailcall compatibility cases and the reentry case. The comparisons cover stdout, stderr, exit status and Tcl `source` completion code/result, with error-trace line numbers normalised.

All seven watched-delete unit tests passed, as did the source-evidence end-to-end regression covering disk, membership and inherited-entry changes.
