# #2438 — W230/W232 when the container is a command substitution

Owner: group 10 agent (session_017u5g3Jg3KYPEPDptkwNyZs). Research on the same fresh binary as notes/2387.

## Reproduction

`w2438.tcl`: no diagnostics; expected W230 at 1:21 and 2:27 and W232 at 3:34. Controls `w2438_controls.tcl`: 1:16 W230,
3:11 W230, 5:17 W232. `w2438_more.tcl` silent on every line. Every line prints empty on tclsh 8.4.20–9.1.0.
`w2438_shadow_control.tcl`: a shadowing `proc list` suppresses the assigned form (W113 only), as it should.

## Cause and plan

The written-word check reads only literal containers; the proven re-run never records a `[…]` word (`proven.rs`
`may_be_proven` rejects `[`; `proven_substitution` returns None for `Part::Command`); and nothing publishes the
operand's value. Plan: a sibling of `proven_word_value` that folds a whole-word command substitution through
`LatticeDriver::fold_cmd_subst` (routes only) at the statement's uses minus `written_before`, built with the same setup
as the per-unit lattice. Line 3 also needs the `string repeat` route (#2437 family). Shares the proven-value owner with
#2387 cause 1.

2026-12-08: an opus subagent drafts the change edit-only on `claude/group10-2438` (branched from the #2387
commit dd53ad47); not built yet.

## Validation (commit 002a5352 on #2387 ac09fd2a, PR #2883)

Restacked onto the current #2387 commit (from f30c82fd), moved into the main worktree. Never built before: compiled
clean. Red (`red.log`, `red-test.log`, with #2387's proven.rs/value_transfer.rs/hover.rs/inlay_hints.rs): the test
fails, CLI and settled LSP 0 diagnostics on `w2438.tcl` and `w2438_more.tcl`. Green (`green-test.log`,
`green-probes.log`): W230 at 1:21, 2:27 (`w2438.tcl`) and 3:24, 4:21 (`w2438_more.tcl`) on both surfaces; `string
repeat` and `lindex` containers silent (no route); shadow control W113 only. Suites (`suites.txt`, --no-fail-fast,
C.UTF-8): tcl-compiler 10530, tcl-lsp-core 3712, tcl-cli 353. vt check OK. First rust-check: `clippy::similar_names`
(`routes`/`routed` in a value_transfer unit test) -> renamed `count`; then rust-check and prep-pr pass.
When #2387 (#2868) and #2437 (#2877) merge, merge rust in: the W230 KCS paragraph both rewrite will conflict.

## Codex P2 on PR #2883 (nested declared command)

Real: `SubstitutionRoutes::evaluate` checked only the outer head against the document's declarations; the driver
resolved nested heads against the registry alone. Fix `b02b4c75`: `LatticeDriver` carries an optional
`DocumentCommandSurface` (set only by SubstitutionRoutes) and `trusted()` refuses a declared name, so the head guard
went. `codex-p2-run.txt`: red (HEAD~1 value_transfer.rs) test fails at tests.rs:2232 and both surfaces report W232 at
5:40 of `w2438_stub.tcl`; green: gone, `w2438_nested.tcl` (no stub) still W232 1:40. W230 7:11 (`set l [split …]`
under the stub) stays on both, as on rust: finding C195. Suites tcl-compiler 10530, tcl-lsp-core 3712, tcl-cli 353;
rust-check and prep-pr pass. Pushed; replied 4853322130 on thread 4852591988 and resolved; PR body updated.

## Merge-train fix (S16): stub rule in every driver

The train review on #2883 (2026-12-09 10:16Z) asked for the stub rule in the trust check every driver uses (C195).
Commit 3606419c: `ModuleCommandMutations::with_document_declarations(declared, registry)` adds the document's
stubbed builtins (and a qualified stub's shadowed builtin) to the mutations' `names`; applied in
`compilation_unit::prepared_command_trust` (the unit seam: lattice, optimiser, interprocedural, LSP db) and the
analyser's `whole_file_command_trust` (walk-time folds). The `LatticeDriver::surface` field from b02b4c75 is removed.
Tests: diagnostics rows `set l [split …]; lindex $l 9` (control W230 / stubbed none) and
`optimiser::propagation::o129_leaves_a_builtin_the_document_declares`. Run log: `fix2438b-run.txt`.
Conflicts with rust (#2824's generated doc) are left to the train, which merges rust in at each PR's turn.

Amended before push to 2b06f1e6: `cargo fmt`; `build_with` was 103 lines (clippy `too_many_lines`), so
`prepared_command_trust` takes `options`; retired-api-gate flagged `DeclaredSurface` in command_binding.rs, so
`with_document_declarations` takes a `DocumentCommandSurface`. Gates on 2b06f1e6 (`gates-s16.txt`): vt OK,
tcl-compiler 10531 passed / 0 failed, rust-check and prep-pr exit 0. Pushed 2b06f1e6; replied on #2883
(7551900587); PR body updated (Summary S16 bullet, Validation red/green row, checklist). C195 -> PR open.
