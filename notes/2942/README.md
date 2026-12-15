# #2942 registry alias pairs and #1796 frame reach

The [frame-alias fixture](repros/frame-alias-controls.tcl) preserves the three procedure shapes from [#1796](https://github.com/bitwisecook/tcl-lsp/issues/1796) and adds a second same-frame alias pair with computed source and destination names. Tcl 8.4.20, 8.5.19, 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0 all exit successfully with empty stderr and this output.

```text
embedded 1
same-frame 1
wrapper-distance 2
computed {3 4}
```

Run `tclsh9.0.4 notes/2942/repros/frame-alias-controls.tcl` and repeat with the pinned releases. The [dispatch controls](repros/frame-alias-dispatch.tcl) exercise a late alias to `uplevel`, retargeting that alias to the current frame, constructed command lists with dynamic frame selection, and an alias to `eval` around computed `upvar` pairs. All eight reference builds exit successfully with empty stderr and this output.

```text
late-alias selected
same-frame-alias original
constructed-caller selected global
constructed-same-frame original global
constructed-global original selected
computed-alias {4 4} {3 5}
```

The [minimal wrapper](repros/relative-wrapper-depth.tcl) prints `2` under all eight references. An exploratory replay on a fresh `fb95256f8` build from the #2943 worktree reproduced three changes in `tcl opt --profile full`. O100 folds the wrapper's return to `1`. O126 drops `set local 1` after the embedded alias and `set right 4` after the computed alias. The combined program prints `embedded 0`, `wrapper-distance 1` and `computed {3 2}`, where Tcl prints `embedded 1`, `wrapper-distance 2` and `computed {3 4}`. The same-frame result stays `1`.

For both failing scripts, the generic and five release-specific rewrites change stdout under all eight references, with the original exit status, Tcl result and stderr preserved. All 48 dispatch-control comparisons match. Use `tcl explore --dialect tcl9.0 --show opt --json` on the two cases to see the responsible rewrites. The shared #1796/#2942 worktree at `fb95256f8` is ready for the fail-first replay.

A clean `fb95256f8` build in the dedicated #1796/#2942 worktree confirmed all 24 CLI and settled LSP comparisons. TclVM matches the original Tcl transcripts in all 24 cases. The 144 rewrite comparisons reproduce the two failing fixtures in 96 rows and preserve the dispatch control in 48. The fresh products were built with `cargo build --locked -p tcl-cli -p tcl-lsp-server -p tcl-vm-cli`, and both surfaces used the pinned release dialect with fresh binaries. The three CLI regressions exercise the wrapper, embedded alias and computed pair independently. [Wrapper report](https://github.com/bitwisecook/tcl-lsp/issues/1796#issuecomment-7718238078) [Computed-pair report](https://github.com/bitwisecook/tcl-lsp/issues/2942#issuecomment-7718236927)

Run `cargo test --locked -p tcl-cli --test value_transfers_cli_witnesses frame_alias_rewrites_ -- --nocapture`. On `fb95256f8` all three tests exit with the expected failures. Tcl 8.4.20 prints `2`, `1` and `3 4` from the originals, and `1`, `0` and `3 2` from the rewrites. The three regressions are committed in `ab861b919`. The issue branch merged `06e0bc15a` at `1b1991b30` before the candidate work. The first candidate carries relative frame selections through procedure call groups and uses resolved variable-cell alias transitions to protect stores. Compilation and the focused regressions are running.

Candidate `2b6cd4136` passes the three original CLI regressions. The [embedded caller alias](repros/embedded-caller-alias.tcl) extends the same #1796 frame projection to a level-1 alias inside a command substitution. The first candidate keeps the linked store in `p` and folds the caller return to `1`. All eight Tcl references print `2` from the original and `1` from the Tcl 9.0-profile rewrite. The [computed-local control](repros/embedded-computed-local.tcl) prints `2` throughout. The extracted fourth CLI regression exited 101 for the exact return change on Tcl 8.4. The registry-pair migration and this caller summary are in progress.

The caller summary now shares recovered substitutions with the global-write summary. All four focused CLI regressions passed on the source recorded in `7a8c5beb2`. The registry-pair migration passed 172 existing `upvar` tests. The integrated candidate `5c922a178` shares frame composition between caller and global effects. Its fresh CLI and settled LSP outputs agree on all 40 rows, and its original TclVM execution matches all 40 Tcl reference transcripts. The five fixtures match in all 240 original and rewritten runs across six optimisation profiles and eight reference builds, including stdout, stderr, Tcl result and exit status. The registry, compiler and CLI suites passed 1,488, 10,714 and 462 tests. Candidate 5ead78423 groups alias observations and passes workspace Clippy and all 10,714 compiler tests with the Tcllib corpus available. The CLI rerun and both gates follow.

While the CLI suite reran on `5ead78423`, two variants of the frame-depth witness exposed the remaining O100 rewrite. Place the call to `deep` inside a [substitution in the inner wrapper](repros/embedded-wrapper-inner.tcl), or the call to `w2` inside a [substitution in the middle wrapper](repros/embedded-wrapper-middle.tcl). The original prints `2` and the rewrite prints `1` in all 96 comparisons across the two variants, six profiles and eight Tcl interpreters. A [substitution in the outer caller](repros/embedded-wrapper-control.tcl) and a [substitution containing the frame selection](repros/embedded-uplevel-selection.tcl) preserve all 96 corresponding comparisons.

On Tcl 9.0.5 the [literal alias to the inner procedure](repros/embedded-wrapper-late-alias.tcl) shows the same `2` to `1` change. The [computed head](repros/embedded-wrapper-dynamic.tcl) and [list-built eval](repros/embedded-wrapper-eval.tcl) preserve `2`. The extracted regression `frame_alias_rewrites_preserve_a_write_through_an_embedded_wrapper` exited 101 on the Tcl 8.4 original and rewritten output before commit `6816212cb`. Candidate `b5500b1a4` records resolved embedded procedure calls in the same frame summary as direct calls. The expanded fresh replay and validation follow.

Fresh `b5500b1a4` products passed the fail-first embedded-wrapper regression. The full replay matched all 96 CLI and settled LSP diagnostic pairs and TclVM transcripts. All 576 original-versus-rewrite comparisons matched stdout, stderr, Tcl result and exit status across the 12 fixtures, six profiles and eight reference builds. The expanded controls include both embedded-wrapper positions, the outer substitution, the selected-frame substitution, the terminal alias, the computed head and list-built `eval`. The affected crate suites and release gates are running. [Issue update](https://github.com/bitwisecook/tcl-lsp/issues/1796#issuecomment-7720478598)

Four additional controls call the inner procedure through [literal `eval`](repros/direct-eval-wrapper.tcl) or [same-frame `uplevel`](repros/direct-current-frame-wrapper.tcl), either as a direct statement or inside an [eval substitution](repros/embedded-eval-literal-wrapper.tcl) or [uplevel substitution](repros/embedded-current-frame-wrapper.tcl). The fresh `b5500b1a4` build preserves all 32 CLI/LSP and TclVM comparisons and all 192 Tcl rewrite comparisons for those controls. Together the two replays cover 128 product comparisons and 768 rewrite comparisons.

Candidate `b5500b1a4` passed all 10,714 compiler tests with the Tcllib corpus available and all 463 CLI tests, including the five frame-alias rewrite regressions. The registry suite passed 1,488 tests on its last source revision. `make rust-check` and `make prep-pr` follow.

`make rust-check` and `make prep-pr` passed at `b5500b1a4`. The negative VSIX packaging fixtures failed as expected within the passing contract. The pre-push gate left the source tree clean. [PR #3031](https://github.com/bitwisecook/tcl-lsp/pull/3031) is open into `rust` on the verified commit. CI and review are running.

Review found that a workspace pack can emit a known caller-frame alias and a widening for a different, computed pair in the same invocation. The current summary skips widening whenever it sees any alias pair. The [workspace repro](repros/workspace-alias/input.tcl) declares `probe::alias` in the workspace pack and binds it to Tcl's `upvar` in a separate driver. Run `tclsh<release> runtime.tcl input.tcl` from the repro directory. All eight references print `2` and return an empty script result. `tcl opt --profile full --dialect tcl8.6 input.tcl` from that directory loads the pack. [Review finding](https://github.com/bitwisecook/tcl-lsp/pull/3031#discussion_r4923510657)

On fresh `b5500b1a4` products the workspace-pack arity control and four alias fixtures agree in all 25 CLI and settled LSP comparisons. O100 replaces `return $x` with `return 1` in all 48 rewrites of the mixed pair. All 144 literal, native and disjoint controls preserve stdout, stderr, Tcl result and exit status. `cargo test --locked -p tcl-cli --test value_transfers_cli_witnesses frame_alias_rewrites_preserve_a_computed_pair_from_a_workspace_pack -- --exact --nocapture` exited 101 at Tcl 8.4.20 with `1` from the rewrite and `2` from the original. The fail-first test is `b643c6f42`. Candidate `a45d61f71` carries unresolved widening into the caller summary while retaining known alias pairs.

Fresh `a45d61f71` products passed the focused CLI regression and all 40 workspace-pack CLI and settled LSP comparisons. All 336 original-versus-rewrite rows match stdout, stderr, Tcl result and exit status. The expanded cases preserve the mixed pair in a substitution and in same-frame `uplevel`, and still fold the caller read to `1` when either the literal pack alias or the native computed alias selects a disjoint variable. The original frame replay also passed all 128 product comparisons and 768 Tcl rewrites.

The follow-up passed all 10,714 compiler tests with Tcllib available and all 464 CLI tests. `make rust-check` and `make prep-pr NPROC=4` passed at `a45d61f71`. The pre-push gate left the worktree clean, and the new head is on PR #3031. [Review reply](https://github.com/bitwisecook/tcl-lsp/pull/3031#discussion_r4924040747) [Re-review request](https://github.com/bitwisecook/tcl-lsp/pull/3031#issuecomment-7722909123)

Re-review completed on `a45d61f710f115313932af004006d3df14462e25` with no findings and the original thread resolved. CI is still running on that commit. [Re-review result](https://github.com/bitwisecook/tcl-lsp/pull/3031#issuecomment-7721463875)

PR #3031 merged into `rust` at `e1dd49dafa3cd8d1c4aa4a0767ad108f01325657` after 32 CI checks passed. Its tree matches the reviewed head. [Merged PR](https://github.com/bitwisecook/tcl-lsp/pull/3031)

The clean merged build matched all 168 CLI and settled LSP diagnostic pairs and all 128 frame TclVM transcripts. All 1,104 original-versus-rewrite comparisons matched stdout, stderr, Tcl result and exit status. The six CLI regressions and all 52 `cfg_builder::upvar_info::tests` passed on the same merge commit. GitHub confirms both issues are closed as completed. [#1796 verification](https://github.com/bitwisecook/tcl-lsp/issues/1796#issuecomment-7723651706) [#2942 verification](https://github.com/bitwisecook/tcl-lsp/issues/2942#issuecomment-7723653167)
