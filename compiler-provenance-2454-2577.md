# Compiler provenance for #2454, #2523, #2530, #2531, #2534 and #2577

Checked live GitHub and `git ls-remote origin refs/heads/rust` at 80123000f5f1ee3acc2a95ab5ddd6f3e651b3329, equal to local `origin/rust`. Product and Tcl observations below are the saved fresh results from `status.json`. This was a source and metadata review without Cargo or repository edits.

| Issue | Live state and labels | Owning code present on rust | Verdict |
|---|---|---|---|
| #2454 | Closed completed, bug, compiler | Compiler SCCP nested expression service and SSA input, `value_transfer.rs` `nested_command`, `076334851` and `4e15af0ad`; adjacent hidden-read backport `8d45024ce` (#2565) adds an if-condition W220 witness, not the fused value-position I230 fix. | Exact top-level seed and false control now behave as expected. The recorded work fix `3113a9097e` and precursor `7844511c08` diverged from rust. Its native source-context implementation and named test are absent on rust. No issue-specific merged fix verified. |
| #2523 | Closed completed, bug, compiler | Compiler SSA/SCCP loop diagnostic settling, `analyser/diagnostics/dataflow.rs` `loop_writes` and `loop_start_integer`, `1d5fbc1f7` / `5bf6eb1b9`. Rust still uses `fu.ssa.var_symbol`, whereas the work change selected the loop's own reads and then reset the deferred root's representation world. | Exact three-line document emits all three W241, terminating control clean. Work's `9c3f2b9b88` and `a02a670775` diverged from rust. Rust's prior mechanism explains the clean result. |
| #2530 | Closed completed, bug, compiler | Compiler SSA `phi` taint `taint.rs:1926` (`341d49038` and earlier), sink statements read `env.uses` in `emit_sink_warnings` (`4e403da80` / `341d49038`), directly selecting their SSA version. | Exact four post-loop reads are clean and tainted control still emits T101. The historical positioned-read APIs and regression test are absent, and GitHub Compare returns 404 for the recorded `fbd6c9dcb1`. No issue-specific merged fix verified. The reported separate lindex case is covered by #2534. |
| #2531 | Closed completed, bug, compiler | Compiler taint `expr_command_taint` uses the ordinary `word_taint` route for embedded commands, `12f36e388` and `9574681db`. Rust does not have the work route’s `retained_taint_substitution` or source-position token fix. | Exact seed has I230 and no T100, tainted eval control has T100. Work's `9c3f2b9b88` diverged from rust. No issue-specific merged fix verified. |
| #2534 | Closed completed, bug, compiler | Compiler SCCP/bounds and taint owners. `analyser/bounds_checks.rs` renders W230 with the proven list/index, and SSA taint uses its normal branch and sink routes. No `resume_representation_world_at` on rust. | Exact input reports W230 only, the in-range control is clean, and Tcl returns empty. Work's `9774b9a792` diverged from rust. The unmerged stamp-resumption change is specifically shaped for the work representation model. |
| #2577 | Open, no labels | Compiler taint `emit_branch_condition_warnings` uses the condition block's `exit_versions` for the symbol, introduced by `d7c136171` (#873). The same selector is in the peeled v2.2.6 tag `ba670885a`, an ancestor of rust. | Exact isolated snippets and positive controls behave as expected. Historical VS Code workspace unavailable. No issue-specific merge or release change established. |

GitHub Compare gave `diverged` for 3113a9097e, 7844511c08, 9c3f2b9b88, a02a670775, 549b68d6bd, and 9774b9a792, with the same merge base ed694de47cbbeff0bb9f5cd5888cc336e1e8a463. Search of `git grep origin/rust` did not find the work fixes' named regression tests or source-receipt entry points. The existing `w241_for_step_provably_infinite` test is on rust and predates the report and work fix. Source provenance establishes earlier or alternate implementation, while saved native product checks establish the behavior on rust.

Issue closure receipts
- https://github.com/bitwisecook/tcl-lsp/issues/2454#issuecomment-6887142264
- https://github.com/bitwisecook/tcl-lsp/issues/2523
- https://github.com/bitwisecook/tcl-lsp/issues/2530#issuecomment-6727122283
- https://github.com/bitwisecook/tcl-lsp/issues/2531#issuecomment-6784025613
- https://github.com/bitwisecook/tcl-lsp/issues/2534#issuecomment-6809195990
- https://github.com/bitwisecook/tcl-lsp/issues/2577#issuecomment-7395706707
