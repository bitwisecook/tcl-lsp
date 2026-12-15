# #2944 loop facts and deferred decisions

The native baseline covers the [loop-bound and step report](../2452/w2452.tcl), the [rotated `for` report](../2384/exact.tcl) and its [nested and control-flow variants](../2384/variants.tcl), and the [list index](../2387/w2387_repro.tcl), [range](../2387/w2387_lrange.tcl) and [loop range](../2387/w2387_lrange_loop.tcl) controls from #2387. Run `tclsh8.6 notes/2384/variants.tcl` from the tracker root and repeat for each script and reference interpreter.

Tcl 8.4.20, 8.5.19, 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0 agree on all 48 runs. The rotated report prints `6`. Its variants print `6`, `3`, `101 51 6 5 101 101` and `6 0 6 6` on separate lines. The loop-bound script defines its procedures and produces no output. The index and loop-range cases print one and two lines of `<>`, respectively. The range case prints one blank line. Each script exits 0 with empty stderr.

Fresh product verification will check the original positions and the different verdicts for a false first test, a false post-step test, a proven bound and step, and a loop-dependent index. The existing [#2452](../2452/README.md) and [#2384](../2384/README.md) receipts record the expected diagnostics.

An exploratory replay on the freshly built frame-alias candidate `5c922a178` matched CLI and settled LSP positions and TclVM and Tcl transcripts in all 48 rows. `w2452.tcl` reports W241 at CLI 1:28, 2:38, 3:38 and 4:47. `exact.tcl` is clear, and `variants.tcl` reports W240 only at 3:15. The three index and range fixtures retain the W230 positions in the #2387 green receipt. Dedicated issue-worktree verification follows.

The dedicated `codex/audit-2944-loop-facts` branch fast-forwarded from `06e0bc15a` to `rust` `e1dd49daf` before its baseline. The migration needs to preserve the condition span after loop rotation, along with the separate points at which W140, W304 and loop candidates are decided during the post-walk passes.

The [nested rotated-loop control](repros/nested-rotated.tcl) prints `6` with empty stderr and exits 0 under all eight Tcl references. In the exploratory `a45d61f71` products, the Tcl 8.6 and 9.0 profiles publish W240 only on the nested loop, at CLI `2:23` and settled LSP `1:22`. It is queued with the six original controls for the dedicated worktree replay.

The [deferred-decision control](repros/deferred-decisions.tcl) prints `42 1 1 1` under all eight Tcl references and under TclVM on the five release profiles. Exploratory `3a5eef699` products agree across both surfaces on Tcl 8.6 and 9.0. W140 appears only on the missing interpreter at CLI `5:17` and settled LSP `4:16`. W304 appears only on the pattern without `--` at CLI `8:12` and settled LSP `7:11`. The dedicated replay now includes both the nested loop and these deferred cases.

The fresh baseline at `e1dd49daf` passed all 64 CLI and settled LSP pairs and TclVM transcripts across the eight fixtures and eight Tcl releases. It reproduced the recorded W240 and W241 positions and the W140 and W304 positions of the deferred control. The fail-first `nested_loop_facts_keep_the_entry_test_and_the_start_value_together` regression at `559c21caf` failed with Rust E0432, `unresolved import super::LoopFacts`. It reads the outer and inner loops' entry and post-step verdicts and checks that each verdict retains its own start value. Run `cargo test --locked -p tcl-compiler --lib nested_loop_facts_keep_the_entry_test_and_the_start_value_together -- --nocapture` in the dedicated worktree.

The candidate at `d9d0b7d9c` constructs one view per loop candidate from the matched CFG/SSA loop and the existing SCCP facts. It also shares the queued loop, W140 and W304 sites between the analyser and isolated body fragments. Each phase consumes its own sites. Fragment rebasing shifts the existing token, diagnostic and fix spans before the sites return to the shell analyser.

The first compiled regression run at `cdeb54479` reached the four assertions and failed at the outer-loop verdict. The setup had made each span from the length of the braced source word. The follow-up at `2de91bf9c` uses the condition span recorded by each lowered `for`, while keeping all four expectations. The branch merged current `rust` into `3fcb00263` without conflicts.

A probe linked against freshly built `rust` `d74864b26` found the outer condition at byte span `18..29` and the inner condition at `68..79`. The test's source slices had ended at `30` and `80`. The applied tests are false in both cases. Only the outer loop has a proven true entry test, and their starts are `0` and `3` respectively. The settled LSP W304 action also replaced only `$pattern` with `-- $pattern` in the deferred-decision control. Each of the eight Tcl references agreed between the original and the preview on stdout, stderr, Tcl result and exit status.

The focused regression passed on `3fcb00263`. Fresh `tcl-cli`, `tcl-lsp-server` and `tcl-vm-cli` products on the same commit repeat all 64 initial comparisons and all 72 [W140 load-order comparisons](../2943/README.md) with the same transcripts and positions. The settled LSP W304 edit selects the same argument and preserves stdout, stderr, Tcl result and exit status under all eight Tcl references. The compiler suite, `make rust-check` and `make prep-pr` are running one at a time.

`cargo test --locked -p tcl-compiler` passed 10,715 tests, with six existing ignored cases. `make rust-check` passed. `make prep-pr NPROC=4` reached the Rust smoke tier after formatting, code generation, lint and type checks passed.

The Rust smoke tier passed all 30 tests and `make prep-pr NPROC=4` left the worktree clean. The exact tested head `3fcb00263b657ac003003feed6fc4cb24be8b211` is open into `rust` at `d74864b26`. CI and review are pending. [PR #3033](https://github.com/bitwisecook/tcl-lsp/pull/3033)

Review completed on `3fcb00263b657ac003003feed6fc4cb24be8b211` with no findings or review threads. CI is still running. [Review result](https://github.com/bitwisecook/tcl-lsp/pull/3033#issuecomment-7726244544)

PR #3033 passed 32 CI checks and merged to `rust` at `91bc60a18ed458a5d09159020eecf891a174d066`. The fresh merged product replay and the loop, load-order, option-terminator and isolated-body regressions are running.

Fresh `91bc60a18` CLI, settled LSP and TclVM products passed all 64 original comparisons and 72 load-order comparisons across the eight pinned Tcl releases. In the nested-loop case W240 still points only to the inner condition at CLI `2:23` and LSP `1:22`. The deferred control still reports W140 at CLI `5:17` and LSP `4:16`, and W304 at CLI `8:12` and LSP `7:11`. The W304 edit targeted the expected argument and preserved all eight Tcl executions.

The clean merged checkout passed `cargo test --locked -p tcl-compiler --lib` with each filter in order: `nested_loop_facts_keep_the_entry_test_and_the_start_value_together` (1), `2289` (5), `w304` (28) and `interp_eval_in_a_body_is_decided_after_the_graft` (1). #2944 is verified complete and GitHub is closed as completed. [Verification](https://github.com/bitwisecook/tcl-lsp/issues/2944#issuecomment-7726893288)
