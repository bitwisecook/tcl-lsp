# Clean merge replay for PR #3113

A clean detached checkout of rust merge 504254ba69fc09b5c3b4aca4edbcb1f2ec3ff791
built the CLI and LSP from an empty target directory. Both products ran
through tcl_probe.py with --require-fresh. CLI included suppressed warnings
and LSP waited for settled diagnostics. Positions in the TSV files follow
the CLI's one-based and LSP's zero-based conventions.

All 305 CLI and settled LSP pairs match the gated candidate, including all
100 archived #3066 comparisons, 135 reported and supplemental case/profile
pairs, 10 array invalidation pairs and 60 scalar output pairs. All 305 native
outcomes match on pinned Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.
The dict control retains the Tcl 8.4 result, where there is no builtin dict.

The [exact review](https://github.com/bitwisecook/tcl-lsp/pull/3113#issuecomment-7818473677)
on b003dee401 had no findings or open threads. All
[eight required checks](https://github.com/bitwisecook/tcl-lsp/actions/runs/50140615560)
and both local gates passed there. The merge has the exact same tree.
The [older cross-block warning](https://github.com/bitwisecook/tcl-lsp/issues/3118)
is a post-RC follow-up under whiteboard Q02.9.
