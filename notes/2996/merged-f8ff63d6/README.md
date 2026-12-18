# #2996 (C23, C135, C136): clean-build replay of PR #3133 at `rust` `f8ff63d6`

The build is clean: target directory removed, then built at detached `f8ff63d6` in `wt-3060`.
The probes ran with `--require-fresh` against Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0, with `LC_ALL=C.UTF-8`.
Script: [run_2996.sh](run_2996.sh). Witnesses: [witnesses/](witnesses).

- **Optimiser (PR #3133):** [opt-witnesses.txt](opt-witnesses.txt) has 40/40 MATCH. Each witness runs under `tclsh` as written and again after `tcl opt --dialect tclV`; output and exit status match.
  - `set a:::b 3` read by `if 1 "puts \$a:::b"` (m1) or `eval {…}` (o1) is kept on every release.
  - On 8.4, `set م 3` read by `$متغير` (m2, o2) is kept.
  - From 8.5 the Arabic `$` is literal text, so O126 is right there. The `$café` controls (m3, o3) agree with tclsh's `can't read "caf"`.
- **C23 and C135 (`tcl minify --compact`):** [minify-witnesses.txt](minify-witnesses.txt) has 15/15 MATCH. A settled 8.4 LSP rename of `م` edits both `م` and `$م` ([c23-rename-probe.txt](c23-rename-probe.txt)). Both were fixed earlier by #2859 and stay fixed.
- **C136 (expr lexer):** `tcl diag --oracle` on 8.4, 8.6 and 9.1 gives AGREE or AGREE_CLEAN for `$a:::b`, `$a:`, `$café` and `$::::n::v` in `expr` (c136a–d).
- **Regressions on the merge:** the `tcl-cli` test `opt_keeps_a_store_read_by_a_colon_run_or_tcl84_name_2996`, the `optimiser_depth` test `elimination_textual_reads_end_a_bare_name_where_the_lexer_does`, and the two unit tests all pass ([tests.txt](tests.txt)).
- **Jim witnesses:** not run, because no pinned `jimsh` is available and none was fetched.
- **C176 (TclVM `${name}(`):** still open on #2996, scheduled last.
