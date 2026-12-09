# #2332: a procedure that reads `$::g` (substitution form) is summarised as pure

Verdict: **correctness bug, reproduced.** `tcl opt` (O103) changes what tclsh prints on 8.5 to 9.1. On 8.4 it turns an error exit into a clean one.

Environment:
- Binary: /tmp/claude-0/s/288839587561/scratchpad/bin/tcl-2339, which reports `tcl 0.1.0+g709c27f2.dirty`. 709c27f2 is an ancestor of origin/rust cbf5aa4a2c. The four commits between them do not touch interprocedural*, optimiser/propagation.rs, command_binding.rs, cfg_builder/mod.rs or value_transfer.rs.
- Line numbers below are origin/rust (worktree /home/user/wt-triage-summaries at 6ece234, same content for these files).
- Nothing was built (disk constraint), so no test in the diff has been run.

## (a) Reproduction

Repro files are in /tmp/claude-0/s/288839587561/scratchpad/repro/. The first, i2332.tcl:
```
set ::seen 0
proc x {} {return $::seen}
proc y {} {return [set ::seen]}
proc z {} {global seen; return $seen}
proc w {} {return $::ns::v}
```
`tcl-2339 explore i2332.tcl --json`, reading `interprocedural[].pure`, gives:
```
::w {'pure': True}
::x {'pure': True}
::y {'pure': False}
::z {'pure': False}
```
The command form (`y`) and the alias form (`z`) are impure. The substitution forms (`x`, `w`) are wrongly pure.

## (b) Classification and differential

Command: `python3 /tmp/claude-0/s/288839587561/scratchpad/bin/optdiff.py --tcl tcl-2339 d2332c.tcl d2332g.tcl d2332e.tcl`.

d2332c.tcl:
```
set ::seen 0
proc x {} {return $::seen}
trace add variable ::seen read {apply {{args} {puts traced}}}
proc main {} {set unused [x]; return ok}
puts [main]
```
- d2332c.tcl on 8.5, 8.6, 9.0 and 9.1: `DIFF orig=('traced\nok\n', '', 0) opt=('ok\n', '', 0) codes=['O103']`.
- d2332c.tcl on 8.4: `DIFF orig=('', 'can't read "::seen": invalid command name "apply"', 1) opt=('ok\n', '', 0)`. 8.4 has no `apply`, so the read fires the trace, which errors. The fold drops the read, so the error disappears.
- d2332g.tcl is the same with `$::ns::v`. It gives the same DIFF on all five releases.
- d2332e.tcl is the control, using `[set ::seen]`. It gives MATCH on all five releases (O103 does not fire).

Related overlap, not this issue:
- d2332d.tcl, where `::seen` is never set: orig errors with `can't read "::seen": no such variable`, but opt prints `ok`.
- c1.tcl, where a local `$nope` is unset, shows the same orig-errors / opt-prints-`ok` behaviour with no global at all.
- That is O103 not checking `completes` (open issue #2390). The #2332 fix makes `x` impure, so d2332d stops folding too, but #2390 stays open for local reads.

## (c) Root cause

Purity comes from `fixpoint_pure` (rust/tcl-compiler/src/interprocedural.rs:1633), computed over the LocalFacts that `scan_proc` (:1943) produces through `scan_script` and then `scan_statement` (:2455).

`scan_statement` records outer-state effects only in two places:
- Command statements, through `scan_call_facts` and `classify_side_effects_in`. This is why `set ::seen` is GLOBAL_STATE read and impure. `side_effects.rs` target_to_region maps a Global or Namespace variable to GLOBAL_STATE.
- Assignment targets, through `note_assign_global_write` (:2786), which handles writes only.

The Return arm (:2518) only classifies the return kind and scans `[`-substitutions for call edges. A `$::g` / `${::ns::v}` substitution in any word, return value, expression operand or condition is never recorded as a read. The procedure therefore keeps `pure: true` and `effect_reads` without GLOBAL_STATE.

Consumers that trust it:
- O103 `try_fold_static_proc_call`, rust/tcl-compiler/src/optimiser/propagation.rs:1834, with the `summary.pure` path at :2353.
- side_effects.rs `classify_from_callee_summary` (:907, `deterministic: summary.pure` at :945).
- spec-studio `infer_from_body` (rust/tcl-spec-studio/src/infer.rs:162).

## (d) Proposed fix (diff: /tmp/claude-0/s/288839587561/scratchpad/triage/2332.diff, 269 lines)

The change is at the summary's owner, rust/tcl-compiler/src/interprocedural.rs. A new `note_outer_reads` runs once per body, called after `scan_script` in `scan_proc` and in `scan_method_body_facts`.

It reads each executable statement's reads from the shared statement-read owner, `crate::ssa::uses_of_classified`, dropping `UseClass::Quoted`, so `return {$::seen}` stays pure. It also reads:
- If, For and While conditions, through `VarReferenceScanner::scan_expression`;
- non-braced Foreach list words, through `scan_word`;
- recursion into `ir_helpers::nested_bodies`.

A name that `is_global_or_namespace`, or that is in `facts.global_aliases`, adds GLOBAL_STATE to `effect_reads` and calls `mark_impure()`. There is no new token scan and no command-name matching.

Tests:
- interprocedural.rs `a_read_outside_the_frame_is_a_global_read_in_every_form`. It covers 10 read forms plus the caller and pure controls. Red on origin/rust, green with the fix.
- tcl-cli/tests/value_transfers_cli.rs:
  - `o103_keeps_a_call_whose_callee_reads_a_namespace_variable`: `tcl opt` must keep `puts [main]`, and tclsh 8.5 to 9.1 must print `traced\nok` for the source and for the rewrite. Red today because O103 folds.
  - `explore_counts_namespace_substitutions_as_reads`: the tracker's test-first patch, applied verbatim. Red today.
- rust/tcl-spec-studio/src/infer.rs: the existing `a_bodys_effects_answer_and_callbacks_are_read_from_the_summary` is extended to `return [set ::seen]`, `return $::seen` and `return ${::ns::v}`. The two substitution forms are red today.
- Manual: optdiff on d2332c.tcl and d2332g.tcl should go from DIFF to MATCH on 8.5 to 9.1. Not run, since nothing was built.

## (e) Risks and likely churn

- Precision: every procedure that reads a qualified or `global`-aliased variable by substitution becomes impure. Its callers lose O103 folds and side_effects `deterministic`. That is intended, but explorer purity output and any snapshot that shows `pure: true` for such a procedure will change. Candidates, unverified because nothing ran: tcl-cli/tests/cli.rs and report.rs, plus spec-studio example inference. interprocedural.rs:5092–5114 asserts HTTP_STATE only, and GLOBAL_STATE is additive.
- Cost: one extra statement walk per procedure body, reusing the SSA read owner. It is bounded by MAX_INTERPROCEDURAL_WALK_DEPTH.
- O109 (dead pure call deletion) already requires `completes` and was not unsafe here. #2390 (O103 ignores `completes`) remains a separate correctness bug.
- The 2332 and 2407 diffs both insert at value_transfers_cli.rs:1610. Each applies on its own to origin/rust cbf5aa4a2c, but stacked they need a trivial rebase.
