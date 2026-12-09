# #2356 — a `when` handler's binding walk runs in `::when`, its sites are recorded in `::`

Owner: group 15 agent (session claude/determined-dijkstra-altm52). Investigation delegated to an Opus subagent
(read and probe only) and checked here. Binary: `target/debug/tcl`, mtime 2026-12-08T21:24:21Z, built from rust
79857da2 plus the unrelated #2413 `sharedvar` trait change.

## The mismatch (current rust)

- Recorded: `lower_when` lowers the body in the namespace the `when` command sits in, `::`
  (`rust/tcl-compiler/src/lowering/mod.rs` 2833-2838), then files it as the synthetic procedure `::when::EVENT`
  (2846-2850). Body statements record their binding sites with that resolution namespace (`lowering/mod.rs` 2239-2253,
  `lowering_hooks.rs` 186-190; structured hooks through `record_consumed_command_binding`, 1866-1942, 2038-2057).
- Walked: `ir::execution_namespace_for_qname` turns `::when::EVENT` into `::when` (`ir.rs` 2173, used at 2224 and 2267);
  the CFG timeline uses `command_namespace(qname)` (`cfg_builder/mod.rs` 3644, 3897).
- `command_binding_site_is_exact` (`command_binding.rs` 2545) compares `::` with `::when`, returns false, and the
  loop at 2406-2409 marks the state opaque. The handler's states join the module boundary (754, 764) that every
  procedure's timeline starts from (2046), so one binding site in any handler makes every body in the file opaque.

## What reads it

`tcl explore` shows no unknown calls because the unseen-call marker reads `target_resolution_may_be_unknown`
(`cfg_builder/mod.rs` 1192-1198), which ignores the opaque domain. The wide queries do read it:
`exact_procedure_call` → `Function::procedure_calls` → O103 and the value solver's `proves_call`; and
`constructed_script_words`, whose failure marks an opaque binding mutation that withdraws `trusts("expr")`
(O101, O110, O113, O115, IRULE4006 and others). No diagnostic difference was found.

## Discriminating product repro

`target/debug/tcl opt --profile full --dialect f5-irules FILE` ([before-opt.txt](before-opt.txt)):

| file | rewrites |
|---|---|
| [g1](repro/g1_handler_uplevel_noset.irul): HTTP_REQUEST `uplevel 1 [list log local0. hi]; log local0. [expr {2 * 3}]` | O101 |
| [g2](repro/g2_handler_uplevel_set_elsewhere.irul): g1 plus `when CLIENT_ACCEPTED { set v 1 }` | O126 only (O101 lost) |
| [g4](repro/g4_proc_uplevel_handler_noset.irul): the same body as `proc p`, `when { call p }` | O101 |
| [g3](repro/g3_proc_uplevel_handler_set.irul): g4 with `set v 1` in the handler | O126 only (O101 lost) |
| [c7](repro/c7_handler_no_typed.irul) / [c8](repro/c8_handler_typed_then.irul): `log local0. [four]`, c8 adds `set x 1` | O124 O103 / O124 O126 |

g1/g2 is the cleanest: a `set` in a different event withdraws the HTTP_REQUEST fold. `uplevel` draws the analyser's
IRULE2003 safety warning, but it is in TMM's `info commands` (evidence/tcl/bigip-bq-identity-tmm.md). c7/c8 use a
bare proc call, which the rule loader refuses (BIGIP-NAME-057), so they are supporting evidence only. `eval [list …]`
takes the readable-body path and does not discriminate ([e1](repro/e1_eval_noset.irul), [e2](repro/e2_eval_set.irul)).

The handler's real namespace is `::`: appliance evidence on 21.1 logs `[namespace current]` → `::` and
`[info level]` → 0 in TMM `RULE_INIT` (bigip-21-question-answers `evidence/tcl/bigip-bq-identity-tmm.md`). The
compiler's own lowering already uses `::`; only the walk disagrees, so no further appliance question is needed.

## Fix direction

Follow `MethodDef::execution_namespace` (`ir.rs` 1781): `ir::Procedure` carries the namespace lowering used, and the
consumers that derive one from a qname read it (`ir.rs` 2224, `cfg_builder/mod.rs` 3258/3644/3712/3755/3779,
`global_write_info.rs` 182, `interprocedural.rs` 556, `interprocedural/transfer.rs` 436/986/1374,
`codegen/emitter/mod.rs` 293). No registry change; special-casing `::when::` in `execution_namespace_for_qname` would be
a name match in a consumer. Caches keyed on it: `RetainedBindingRoots`, the `function_lattice` memo
(`ModuleCommandBindings` hashes `opaque_domain`), the interprocedural `procedure_calls` hash.

## Separate finding (C149)

[d2](repro/d2_handler_call_cmd.irul): `proc echo {a} { return $a }` with `log local0. [call echo [HTTP::uri]]` in
HTTP_REQUEST. `tcl opt --profile full --dialect f5-irules` comments out `proc echo` (O124 "not called from any
event") while the call stays, so the optimised rule calls a missing procedure. [d4](repro/d4_handler_call_stmt.irul),
with the call in a `set` statement, keeps the proc. Not caused by #2356.

## Fix (branch claude/group15-2356, on rust f427bca5)

Implemented by an Opus subagent in its own worktree, reviewed and re-verified here. `ir::Procedure` gains
`execution_namespace`, set by lowering where each body is lowered: a `proc`'s body namespace (unchanged value),
`lower_when`'s own namespace (`::` for a top-level `when`), a body unit's qname holder (unchanged).
`execution_namespace_for_qname` is deleted; the consumers that derived the namespace from the qname read the stored
value: `Module` script roots (`ir.rs`), the module CFG timeline and upvar scan (`cfg_builder/mod.rs`, `upvar_info.rs`),
`global_write_info.rs`, `interprocedural/transfer.rs` (also hashed into `revision_of`), the codegen emitter, and
`specialise_factories.rs`. `LatticeRequest` and the lsp-db `function_lattice` memo key carry it
(`FnLatticeKey.procedure: LatticeProcedure { qname, execution_namespace }`). Deliberately still qname-derived: internal
call resolution (`resolve_internal_call_with`, `namespace_parts_from_proc`), the generic name+script CFG builders used by
top-level code, body units and uplevel bodies, and body-unit holders (whose qname encodes the namespace).

Red/green:

- Owner test `cargo test -p tcl-compiler --lib an_irules_handler_runs_in_the_namespace_it_was_lowered_in`: before the
  fix FAILED at `command_binding.rs:5477` ("the handler body is a root executing in ::"); after, ok.
- Product test, run here against the unmodified compiler (every non-test change stashed, rust 0f9271d8):
  `cargo test -p tcl-cli --test cli opt_keeps_an_irule_fold_beside_a_set_in_another_handler` → FAILED at
  `cli.rs:1455`, "handler, set in another handler: the `expr {2 * 3}` must fold"; with the fix restored (diff
  byte-identical) → `ok. 1 passed`. It runs g1–g4 through `tcl opt --profile full --dialect f5-irules --source`.
- Subagent's `tcl opt` table: g1 O101 → O101; g2 O126 → O101 + O126; g3 O126 → O101 + O126; g4 O101 → O101.

## PR https://github.com/bitwisecook/tcl-lsp/pull/2840 (commit 750d5c4e76 on rust f427bca5)

Suites, one command at a time on rust f427bca5 + the change (`scripts/dev/agent-build-env.sh`):
`cargo test -p tcl-compiler --no-fail-fast` 10526 passed / 0 failed; `cargo test -p tcl-lsp-db --no-fail-fast` 148 / 0;
`cargo test -p tcl-cli --no-fail-fast` 349 / 0. `cargo xtask value-transfers` regenerated `docs/generated/value-transfers.md`.
`make rust-check` exit 0; `make prep-pr` exit 0, tree unchanged. (A first run was lost to a container restart and re-run
in full.)

Exact-head review: Codex summary comment 7536312149 on 750d5c4 — "Completed", `has_any_findings: false`
(2026-12-09T00:52Z). CI at that point: cargo-deny pending; the base-wide yanked-serde failure (fix in #2821) applies here too.

## Base merge 81832872a2 (rust c15ee09e0a, includes #2821 serde fix)

`git merge origin/rust` (no conflicts), `cargo fmt --all --check` clean, `cargo check -p tcl-compiler -p tcl-lsp-db -p tcl-cli --all-targets` exit 0; pushed so the required cargo-deny re-runs.

User instruction (2026-12-09 ~10:04Z): when all group 15 PRs are ready, pause; do not merge and do not enable auto-merge. auto_merge is null on #2816, #2826, #2840, #2848.

Ready 2026-12-09T12:56Z: #2840 head 81832872a2 — 49/49 checks green (all eight required), mergeable_state clean, Codex no findings, auto_merge null. Awaiting user to merge.

## Merged

#2840 merged by bitwisecook at 2026-12-09T12:56:33Z (merge commit a494d33a5b). `git merge-base --is-ancestor 750d5c4e76 origin/rust` and `... 81832872a2 origin/rust` both true. #2356 itself has been closed (completed) since 2026-11-08, before this audit, so the PR's Fixes line did not change its state; the PR cross-references it. Verified complete.
