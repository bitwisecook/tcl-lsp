# #2934 release character-unit reader

The character-unit regression failed to compile on the baseline with E0433 because indexed text and command character classes had separate implementations. The candidate uses `tcl-syntax::text::UnitReader` for command classes, compiled classes, indexed text and object globbing. A standalone harness passed 37 text, glob, classifier and UTF tests. The test preserves the different Tcl 8.6 projections for indexed text, command classification and compiled classification.

The [reported #2177 character positions](../release-2.2.8/engine-reference/2177/reported-character-indices.tcl) and the [projection controls](repros/character-unit-views.tcl) match the integrated TclVM baseline `80c698726` on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The archived standalone interpreter also matches those controls. Tcl 9.0.4 and 9.1b0 agree with their corresponding pinned release on the reported positions. The issue-worktree baseline build is running at `e3cdf459a`.

Run either script with `tclsh8.6 FIXTURE`, `tclvm --tcl-version 8.6 FIXTURE` and `run_script --quiet --tcl-version 8.6 FIXTURE` and repeat for the other releases. Run `cargo test --locked -p tcl-syntax compiled_and_command_character_reads_agree_with_their_own_units` for the source regression.
