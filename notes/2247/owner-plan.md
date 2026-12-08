# 2247: direct dict implementation command

Checkpoint evidence: on merged 171fb40cb the original tcl8.6 CLI and LSP case still gives W211 on `d`; `dict with` does not. Tcl 8.6 and 9.0 print `1` for both. W002 is fixed. W143 is the deliberate private-implementation warning and should remain.

Two independent facts require work:

1. SSA `uses_in_barrier` (ssa.rs:1851) discovers `creates_scope_alias` only through a selected subcommand, so direct standalone `::tcl::dict::with` never gets its dictionary VarWrite marked as a read of its own def. Establish a registry-owned resolved property/query for this exact semantics and consume it in SSA for both layouts; do not infer it from command spelling. Preserve the subcommand and direct source-coordinate projections.
2. Analyser `handle_dict_with_command` assumes three post-head arguments and dictionary at position 1 (handlers.rs:5154), so the direct two-argument form does not register literal keys. Use a shared invocation/body plan whose argument offset handles both forms (existing `DictWithSemantics::structure`, value_transfer/body.rs:122, already models both), or expose the required layout via the same registry-owned descriptor if the plan's fact inputs are unavailable. Check path and unknown-dictionary conservative behaviour; no name-specific consumer branch.

Separately, `variable_name_role_words` deduplicates by span after VarWrite before VarRead, losing the read for BOTH spellings. This is a navigation/reference issue, not the proven explanation for the W211 asymmetry; preserve both (span, role) if addressing it, with independent tests and consumer review.

Do not stamp `Traits::CREATES_SCOPE_ALIAS` on standalone dict specs as a shortcut. That trait represents upvar-like alias transitions, not this subcommand flag: `ssa.rs:680` suppresses barrier defs; `analyser/handlers.rs:5036` opts out of normal VarWrite binding; `unit_scope.rs:521` and `auto_path_eval.rs:867` treat every argument as a writable variable. This would misclassify dictionary paths and body text and remove required defs. Other consumers widen type inference and alias/liveness handling.

Deterministic guards, before implementation:

- CLI `tcl diag --dialect tcl8.6` and settled LSP original `set d {a 1}\n::tcl::dict::with d {puts $a}\n`: assert no W211 or W002, retain W143. Same `dict with` control lacks all three; direct spelling is currently red on W211.
- Analyser scope-binding guard checks that literal `a` is defined in scope for `set d {a 1}\n::tcl::dict::with d {puts $a}` at the dictionary's word span, compared with `dict with`; assert absent unrelated key for an empty/known literal, and no fabricated constant-key definitions for a dynamic dictionary. This isolates the hook defect from diagnostic suppression; verify expected binding in current test harness before declaring red.
- Registry/SSA guard verifies both forms read and write the dictionary variable by the correct source argument index, while a write-only command stays write-only. If role dedup fixed, separate VarRef test requires both VarRead and VarWrite for the same span in each form.
- Preserve W210 path-sensitive existing body-plan controls (nested path/unknown dictionary) and direct-vs-ensemble source positions; test a shadowed/rebound qualified name as a negative to prevent registry semantics from being applied to user commands.

The hook and scope test drafts use `resolve_analyser_hook_call`'s existing `ResolvedCall` to project the first operand and token span. The qualified spelling currently dispatches to the right hook and drops both `alpha` and `beta` because the handler requires three raw arguments. The tests check both key spans and the unknown dictionary, substituted name and key-path controls through `cargo test -p tcl-compiler --lib dict_with_`. The staged pair applies and formats off tree. No Cargo run yet. An imported or rebound command still needs a scope guard.
