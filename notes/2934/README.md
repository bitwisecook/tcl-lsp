# #2934 release character-unit reader

The character-unit regression failed to compile on the baseline with E0433 because indexed text and command character classes had separate implementations. The candidate uses `tcl-syntax::text::UnitReader` for command classes, compiled classes, indexed text and object globbing. A standalone harness passed 37 text, glob, classifier and UTF tests. The test preserves the different Tcl 8.6 projections for indexed text, command classification and compiled classification.

The [reported #2177 character positions](../release-2.2.8/engine-reference/2177/reported-character-indices.tcl) and the [projection controls](repros/character-unit-views.tcl) matched all 14 fresh CLI, settled LSP, TclVM and standalone comparisons from `rust` `e3cdf459a` in the issue worktree. The native rows cover Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.0.4, 9.1.0 and 9.1b0.

The same test compiled in the baseline worktree exited 101 with E0433 for the missing `UnitReader`. After the ordinary merge from `rust`, the test passed at `aba059e13` as part of all 830 `tcl-syntax` and `tcl-cmd-core` tests and doctests. The fresh candidate matches the baseline diagnostic codes and positions and the complete execution outcomes on all 14 rows. Both `make rust-check` and `make prep-pr` passed. [PR #3024](https://github.com/bitwisecook/tcl-lsp/pull/3024) passed 32 CI checks and merged at `b5111f380`. The clean merged replay passed all 14 product comparisons, 84 rewrite comparisons and 830 crate tests and doctests. [Review of aba059e13](https://github.com/bitwisecook/tcl-lsp/pull/3024#issuecomment-7707026700)

`tcl opt --profile full` also preserves both fixtures for each of the five release-specific dialects and the generic profile. Run each original and rewrite under the five pinned Tcl shells and the two additional patch references. The 84 comparisons matched stdout, stderr, the result through `source` and exit status.

Run either script with `tclsh8.6 FIXTURE`, `tclvm --tcl-version 8.6 FIXTURE` and `run_script --quiet --tcl-version 8.6 FIXTURE` and repeat for the other releases. Run `cargo test --locked -p tcl-syntax compiled_and_command_character_reads_agree_with_their_own_units` for the source regression.

Verified complete and closed after the fresh merged replay. [Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/2934#issuecomment-7707797259)
