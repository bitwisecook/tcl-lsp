# r8-lsp-drafts review

Base `origin/rust` c15ee09e0. Trial merges were run with `git merge-tree` only. Nothing was built or run except tclsh 9.0/9.1 probes for 2838.

## 2797: TclOO class-object methods (#2599): MERGE

The PR adds a shared `class_object_command` / `class_object_method` resolver in `references/object_methods.rs`. References, code lens, definition and rename all use it. It builds on existing facts (`resolved_command_name`, `explicit_import_aliases`, `class_object_receiver_class`) and does no request-time reparse. The direct-dispatch branch of `scan_obj_method_region` moves into `direct_object_method_span` and keeps the same behaviour. Tests are e2e through the LSP and cover references, lens, definition and rename for the namespaced, braced, non-inherited and imported cases.

- nit, `references/object_methods.rs` `class_object_method`: it returns `None` when two records match. A class object that redefines the same method with two `oo::objdefine C method m` writes therefore loses the new resolution and falls back to the old path. Redefinition is legal Tcl, where the last write wins.
- nit: the `objdefine` vs `self method` same-slot rename collision is acknowledged as pre-existing (C137). It is out of scope.

## 2811: rename vs ensemble export glob (#2611): MERGE-AFTER-FIX

The refusal is correct for the stated case, and it reaches the client as a JSON-RPC error through the new `Result<Option<_>, RenameRefusal>` on `rename_proc` / `rename_named_command`. Its only caller is `rename_in_program`, and it compiles with `?`. The e2e tests cover the refusal, a glob that still admits the new name, and a literal export.

- should-fix, `rename_safety.rs` `export_pattern_rename_refusal`: this is a third copy of the "patterns in force, `-clear` revokes" fold, including the literal-pattern test `!p.contains(['*','?','[',']','\\'])` copied character for character. The existing copies are `tcl-compiler/src/analyser/ensemble_exports.rs:exported_procs` (`origin/rust` ~l.143) and `tcl-lsp-core/src/namespace_import.rs:exports_in_effect`. The description says it uses "the same source-order rule ensemble_exports.rs uses", but it does not: `exported_procs` folds every export in the namespace with no position filter, while the PR filters by `e.range.start() < inv.range.start()`. Better to expose one helper from the owner, or record the reaching pattern on the `Exports` provenance, than to re-derive it in the rename gate.
- should-fix (scenario not run): ordering uses raw byte offsets, not the load-order rule that `namespace_import.rs` documents. In `proc main {} { tool work }` written above the `namespace eval tool {…; namespace export wo*; namespace ensemble create}`, `in_force` is empty at the call, so `reaching` is `None` and the gate abstains. The rename then silently produces the broken program #2611 reports, assuming the analyser marks that call `ensemble_dispatch == Exports`. Not reproduced.
- nit: the gate only sees invocations in the defining document's own analysis. A cross-file ensemble call goes unchecked (not verified against the workspace rename path).
- nit: `mixin -append`-style additive cases do not apply here. `literal(pattern) && pattern == old_tail` assumes that literal is always rewritten. That holds for the test (edit at 2:21).

## 2838: W127 on a configurable class behind its support mixin (#2608): MERGE

The Tcl claim holds. tclsh 9.0.5 and 9.1.0 raise `bad property "-zz": must be -size` for a `configure` written on the same class or a plain subclass, and run the written one after `mixin N` (replace). `mixin -append N` also still raises. The fix sits in the W127 owner (`var_command/properties.rs`). `MixinSlot` is a typed enum, it is joined across `oo::define` records in `ClassDef::merge`, and it persists through `StoredMixinSlot`. Persisting it is safe: the serde-reflection fingerprint invalidates stale caches, so no version bump is needed. Tests are a compiler unit test plus LSP e2e, both red-first.

- nit, `oo.rs` `apply_relation_member`: every instance-side mixin write sets `Written`, including `mixin -append`, which does not remove the support mixin (verified above). That is a conservative false negative, but worth a comment or follow-up.
- nit: it regenerates `docs/generated/registry-axes.md`, which nearly every PR in the train touches. Regenerate it after each merge; do not hand-resolve it.

## 2849: completion inside proc/control-body/array-index substitutions (#2733): MERGE-AFTER-FIX (merge after 2859, resolve the lexer API)

No request-time reparse is added. The `tcl-lsp-server/src/lib.rs` diff is tests only: two `with_event_logger` tests assert that warm completions run no Salsa queries. The new work is memoised in the `file_analysis_incremental` → `completion_item_body_analysis(CompletionBodyKey(ItemBodyKey))` query, which is LRU-capped and on the interned-GC list. Control bodies are chosen from the registry (`ArgRole::Body`, clause plan, `Traits::CONTROL_FLOW`). There is no name matching beyond checking that the written head text equals the resolved name. The unit test checks that capture does not change any other analysis fact (`full == plain_full`, `incremental == plain_incremental`). `event_capture_revoked` replaces the `!original_event_bodies.is_empty()` proxy consistently: every clear path goes through `clear_event_substitution_commands`.

- blocker (merge with 2859): there are textual conflicts in `tcl-lexer/src/ranges.rs` and `lib.rs`, and a semantic one. 2859 deletes `scan_bare_var_name`, which 2849's `scan_array_index_observed` body still calls, so a naive resolution does not compile. 2859 also routes the core scan through `scan_array_index_with_var_syntax(..., var_syntax)`. Resolution: make the observing scan the single core function and give it `var_syntax` (`scan_array_index_observed(src, open, syntax, braced_var, var_syntax, observe)`). Then have `scan_array_index` and `scan_array_index_with_var_syntax` delegate to it, and re-export both `bare_var_name_end` and `scan_array_index_observed`.
- should-fix (after 2859), `analyser/scope.rs` `array_index_substitutions`: it finds `(` with `scan_var_name_end_with(bytes, dollar+1, name_allows_high_bytes())`. Under 2859's `VarSyntax::Tcl84` the lexer uses the low-byte rule (`bare_var_name_end`). For a Tcl 8.4 `$<non-ASCII name>([string le])` the two extents differ, so capture silently yields nothing. It fails closed, but use `tcl_lexer::bare_var_name_end(bytes, dollar+1, config.var_syntax)` so the shared owner decides.
- nit: `capture_body` in `commands.rs` (~l.2966) drops `scope_path.is_empty()`. It is safe only because `written_control_owner` needs `event_control_owner` set. I checked this for root and proc-body paths only; I did not trace `namespace eval` / OO method bodies.
- nit: `tcl-lsp-db/examples/tail_profile.rs` lists `item_body_analysis` rows but not the new `completion_item_body_analysis`. In Tcl/iRules files every eligible global proc body now goes through the new query, so the profile under-reports.
- Coherence with 2844 / 2880: `analyser/state.rs`, `per_item.rs` and `handlers.rs` merge cleanly against both (merge-tree). 2844's `clear_run_state` / `BodyFragment` additions and 2849's `event_capture_revoked` / `DeferredBody.completion_owner` / substitution graft are independent. No other open PR constructs `DeferredBody` or `EventSubstitutionCapture`, so the new field breaks nobody. The only 2849/2844 conflict is `docs/generated/registry-axes.md`, which needs regenerating.

## 2779 (draft): iRules TMM bytecode / SessionDB: HOLD, not for this merge train

It is not ready to leave draft.

- blocker: it conflicts with current `rust` in `tcl-bytecode/src/lib.rs` (65 commits behind; base added `OperandEncoding` for 9.1 wide forms, `ce7d9f45f`) and in `tcl-vm/src/value.rs`. The value.rs conflict is semantic. Base's `to_char_text` now calls `forget_canonical_list()` and then `forget_double_digits` (#2484, `2c27b096d` / `81fd5fde2`). The PR renames `forget_canonical_list` to `forget_list_rep` and changes what it does. A rebase has to re-check both behaviours against tclsh.
- blocker, scope: an iRules PR carries engine-wide behaviour changes for every dialect:
  - `tcl-vm/src/value.rs` `forget_list_rep` now drops any list rep (not only canonical lists) to `Str` on string, regexp or script reads.
  - `tcl-compiler/src/codegen/values.rs` folds a list literal only when `fold.invocations.len() == 1`. This changes bytecode for core Tcl.

  Neither has an oracle row or a bytecode-compare check in the PR. They belong in their own PRs with tclsh/fuzz evidence.
- should-fix, evidence: the `llookup` hover rewrite makes BIG-IP behavioural claims ("requires an existing list representation", "invalid pair anywhere makes the result empty", single-match returns the original value). The TMM opcode table (`tmm.rs`, BIG-IP 21.1.0.1) has no provenance. AGENTS.md requires appliance questions and answers to live in `evidence/bigip/questions/`, and the PR adds none.
- Recommendation: split it into the TMM encoder/decoder, the llookup emulator with its evidence, the SessionDB test framework, and the two core VM/codegen changes as separate oracle-backed PRs.

## 2787 (draft): iControl REST / BIG-IP estate (59 commits, ~80k lines): HOLD, not for this merge train

It merges cleanly with current `rust`, but it is not ready to leave draft. The author's own text says live mutations, managed captures and native operation qualification are "disabled pending lab evidence", and it lists open probe items.

- blocker, AGENTS.md "keep the repository lean … never as archives, raw logs, whole configurations": about 60k of the ~80k added lines are `scripts/dev/bigip-probes/results/` (114 files). These include raw appliance logs (`2026-12-07-run/appliance-audit-2026-12-07.txt` at 6.4k lines, `appliance-ltm-…` at 5.6k), 16 `*.hsl.raw` captures, a `.txt.xz` archive and `.scf` config dumps. They also carry lab hostnames and addresses (`bigip.bitwisecook.org`, 10.99.x). None of it goes under `evidence/bigip/questions/` as minimised evidence.
- blocker, scope: one PR carries a new crate (`tcl-bigip-rest`, with new deps `redb`, `ring`, `rustix`, `zeroize`), an encrypted journal, an estate coordinator, fencing, an `f5-query estate-plan` CLI, a VS Code profiler webview, about 5k lines of design docs, and a merged-in evidence branch (`origin/bigip-21-analysis-probes`). It cannot be reviewed as a unit.
- Recommendation: split it into the read-only REST client and decoders (with `f5-cli` migrating off its own `ureq` / `base64`), the profiler replay plus the VS Code view, and the estate/journal/fencing design behind a feature gate. Reduce the evidence to minimised question/answer records. It is independent of the LSP/compiler train, with no shared files with the other PRs here.

## Cohesion

- 2797, 2811 and 2838 touch disjoint files. They merge pairwise cleanly, and cleanly with 2849. 2797 (references/definition) and 2811 (rename) both live in `tcl-lsp-core` but share no API. 2811's `Result` signature change does not touch 2797's object-method rename path.
- 2811 and 2887 both edit `rename_safety.rs` and `tests/e2e/rename_safety.rs`. They merge cleanly.
- 2849 and 2859 both extend the lexer's array-index scanner in different directions: an observer callback in 2849, a `var_syntax` parameter in 2859. They need one combined signature (see 2849).
- 2811 re-derives export in-force logic that already has two owners (see 2811).
- 2838, 2849, 2844, 2859 and others all regenerate `docs/generated/registry-axes.md`. Regenerate it once per merge, not by hand.
- 2779 and 2787 do not belong with the LSP PRs.

## Order

1. 2797, 2838 and 2811 (after its fix), in any order. They are independent.
2. 2859 before 2849. 2849 then rebases onto 2859's `scan_array_index_with_var_syntax` / `bare_var_name_end` and threads `var_syntax` into the observed scan.
3. 2844 and 2880 can land before or after 2849. Only `registry-axes.md` needs regenerating.
4. 2779 and 2787 are excluded from this train and stay draft until they are split and rebased (2779) or trimmed (2787).
