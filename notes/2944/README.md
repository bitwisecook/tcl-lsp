# #2944 loop facts and deferred decisions

The native baseline covers the [loop-bound and step report](../2452/w2452.tcl), the [rotated `for` report](../2384/exact.tcl) and its [nested and control-flow variants](../2384/variants.tcl), and the [list index](../2387/w2387_repro.tcl), [range](../2387/w2387_lrange.tcl) and [loop range](../2387/w2387_lrange_loop.tcl) controls from #2387. Run `tclsh8.6 notes/2384/variants.tcl` from the tracker root and repeat for each script and reference interpreter.

Tcl 8.4.20, 8.5.19, 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0 agree on all 48 runs. The rotated report prints `6`. Its variants print `6`, `3`, `101 51 6 5 101 101` and `6 0 6 6` on separate lines. The loop-bound script defines its procedures and produces no output. The index and loop-range cases print one and two lines of `<>`, respectively. The range case prints one blank line. Each script exits 0 with empty stderr.

Fresh product verification will check the original positions and the different verdicts for a false first test, a false post-step test, a proven bound and step, and a loop-dependent index. The existing [#2452](../2452/README.md) and [#2384](../2384/README.md) receipts record the expected diagnostics.

An exploratory replay on the freshly built frame-alias candidate `5c922a178` matched CLI and settled LSP positions and TclVM and Tcl transcripts in all 48 rows. `w2452.tcl` reports W241 at CLI 1:28, 2:38, 3:38 and 4:47. `exact.tcl` is clear, and `variants.tcl` reports W240 only at 3:15. The three index and range fixtures retain the W230 positions in the #2387 green receipt. Dedicated issue-worktree verification follows.

The dedicated `codex/audit-2944-loop-facts` branch fast-forwarded from `06e0bc15a` to `rust` `e1dd49daf` before its baseline. The migration needs to preserve the condition span after loop rotation, along with the separate points at which W140, W304 and loop candidates are decided during the post-walk passes.

The [nested rotated-loop control](repros/nested-rotated.tcl) prints `6` with empty stderr and exits 0 under all eight Tcl references. In the exploratory `a45d61f71` products, the Tcl 8.6 and 9.0 profiles publish W240 only on the nested loop, at CLI `2:23` and settled LSP `1:22`. It is queued with the six original controls for the dedicated worktree replay.

The [deferred-decision control](repros/deferred-decisions.tcl) prints `42 1 1 1` under all eight Tcl references and under TclVM on the five release profiles. Exploratory `3a5eef699` products agree across both surfaces on Tcl 8.6 and 9.0. W140 appears only on the missing interpreter at CLI `5:17` and settled LSP `4:16`. W304 appears only on the pattern without `--` at CLI `8:12` and settled LSP `7:11`. The dedicated replay now includes both the nested loop and these deferred cases.

The fresh baseline at `e1dd49daf` passed all 64 CLI and settled LSP pairs and TclVM transcripts across the eight fixtures and eight Tcl releases. It reproduced the recorded W240 and W241 positions and the W140 and W304 positions of the deferred control. The fail-first `nested_loop_facts_keep_the_entry_test_and_the_start_value_together` test is compiling in the dedicated worktree.
