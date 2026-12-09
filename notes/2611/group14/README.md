# #2611 / C6 — group 14

Owner: group 14 agent. Fresh debug server from rust 79857da2 (+ #2584 lens-only change), LSP 0-based.

exact.tcl (`namespace export wo*`): References at `proc work` (1:9) → 1:9 decl, 5:11 `tool work`.
Rename to `job` edits 1:9 and 5:11 only, leaving `wo*`; `tool job` then fails (C6).
literal-control.tcl (`namespace export work`): rename edits 1:9, 2:21 (export word) and 5:11.

## Oracle (tclsh 8.6.18, 9.0.5, 9.1.0 identical)

`work` → `job` under `wo*` (declaration and call renamed, pattern left): `unknown subcommand "job": namespace ::tool
does not export any commands`. `work` → `worker` under `wo*`: prints 1. Literal `export work` → `export job` with
the proc and call: prints 1.

## Regression (red first, branch claude/group14-2611 from rust ad097fb3)

Appended to `tcl-lsp-server/tests/e2e/rename_safety.rs`. `cargo test -p tcl-lsp-server --test e2e 2611` on the
unchanged base: `fp_rename_refuses_a_name_the_ensemble_export_glob_no_longer_admits_2611` FAILED ("the refusal must
name the pattern and the new name, got null"); the `worker` and literal controls already passed (red-e2e.log).
Fresh server (red-probe.txt): rename to `job` returned edits 1:9, 5:11 only.

## Fix

`tcl-lsp-core/src/rename_safety.rs` `export_pattern_rename_refusal`; `rename.rs` `rename_proc` /
`rename_named_command` now return `Result<Option<_>, RenameRefusal>` so the refusal reaches the client as a JSON-RPC
error. For each `Exports`-provenance invocation that reaches the proc, the patterns in force are those of the
proc's namespace written before the call (the analyser's own source-order rule in `ensemble_exports.rs`, `-clear`
honoured). The gate abstains if no in-force pattern matches the old name, and refuses if none admits the new tail
(a literal pattern equal to the old name counts, since rename rewrites it).

## After (green-probe.txt, fresh server)

`job`: `LSP error -32600: ::tool exports work to its ensemble through namespace export wo*, which does not match
job, so this ensemble call would fail after the rename`. `worker`: edits 1:9, 5:11. Literal control: 1:9, 2:21,
5:11. late-call.tcl (an earlier proc body also calls `tool work`): refused, via the later top-level call.

## 2026-12-09 12:20Z — merge-train review (10:14Z): S22 owner + load order, fixed in e2f11666

- S22: the gate re-derived the export fold and the literal test. Now `definition::exports_in_effect_at` (the
  same-document binding of `namespace_import::exports_in_effect`, which `exported_at_import` also uses via
  `document_export_events`) answers the patterns in force, and both the gate and the analyser's `exported_procs`
  use `tcl_syntax::glob::is_literal` (one rule; `]` alone is not a metacharacter, matching TclMatchIsTrivial).
- Load order: train/clear2*.tcl — a call in `main` (defined after the ensemble, literal `namespace export work`)
  with a top-level `namespace export -clear; namespace export wo*` below it. tclsh 8.6.18/9.0.5/9.1.0: `w`;
  work->job fails `unknown subcommand "job"`; work->worker and a top-level call above the clear still print `w`.
  Old byte-offset gate allowed work->job; new gate refuses. Red (train/red-e2e.txt): only the refusal test fails;
  green (train/green-e2e.txt): 7/7 #2611 e2e.
- The reviewer's exact program (call in a body written above the ensemble) is not marked as an ensemble dispatch
  by the analyser at all (C203); cross-file calls are not resolved by the workspace tier at all, `-map` too (C202).
  Both are outside the gate.
- Gates: tcl-compiler 10,528 passed on e2f11666; tcl-lsp-core/server failed only on a full disk (cleaned); rerunning.
