# #2143 triage - false W123 for a call to a `subst -nocommands` factory child

Binary: /tmp/claude-0/s/288839587561/scratchpad/bin/tcl-2339 (mtime 2026-12-09 01:43 UTC). Source read at origin/rust 6ece234d (the main checkout is at 709c27f2, 2 behind; relevant files not affected). Positions below are 1-based line:col as printed by `tcl diag`/`--json`.

## (a) Reproduces: YES (only the W123 half)
Repro /tmp/claude-0/s/288839587561/scratchpad/w/e6.tcl (issue text verbatim). `tcl-2339 diag w/e6.tcl --json`:
- 1:30 W214 Parameter 'd' of proc '::Configure' is unused (correct)
- 4:1  W214 Parameter 'x' of proc '::port' is unused  (span fix from 9906d6af4 is in: anchored at the factory call, no longer 1:1)
- 5:7  W123 "Unknown command 'port'. The call widens ... `# tcl-lsp: stub port ...`" (FALSE POSITIVE)
Control (w/f1.tcl: same factory, plus `nosuch 1`): W123 still fires for `nosuch` at 6:7 - correct, must stay.
Control (w/f3.tcl: call `port 1` with no `Configure port ...` call): W123 fires - correct, must stay.

## (b) Real Tcl
tclsh8.6 and tclsh9.0 on e6.tcl print `8080`; on f1.tcl 8080 then `invalid command name "nosuch"`; on f3.tcl `invalid command name "port"`. So W123 on e6 line 5 is wrong.

## (c) Root cause
Two separate models of "which procs exist":
- The W123 pass is driven by the CST source walk. `register_proc_definition` (rust/tcl-compiler/src/analyser/handlers.rs:2268) fills `result.all_procs` only from `proc` statements written in the source; `proc $name ...` inside Configure registers an unresolvable dynamic name. `build_w123_known_names` (analyser/diagnostics/unresolved.rs:514, proc tables from `all_procs` at ~537-567) and `emit_w123_for_invocations` (unresolved.rs:1125) therefore never see `::port`.
- The child `::port` exists only in the IR: `specialise_factories` -> `register_synthesised` (rust/tcl-compiler/src/specialise_factories.rs:146) inserts it into `module.procedures`, called from compilation_unit.rs:1437 (and unit_scope.rs:1793). That unit is built later, in `emit_cfg_ssa_diagnostics_with_cu` (analyser/diagnostics.rs:452), which is where the child's W214 comes from (dataflow.rs:1297) - hence W214 knows `::port` but W123 does not. W123 is emitted at state.rs:3385, before the unit exists.
- `settle_w123_widening(cu)` (unresolved.rs:181, called diagnostics.rs:458) already post-edits W123 diagnostics using the unit, so there is precedent for a unit-driven W123 settle step.
Note: the dynamic-name proc is not a "dynamic provider" (has_dynamic_providers, commands.rs:1946-1970, 3146) so there is no blanket widening; adding one would also silence `nosuch` (control above) - wrong.

Adjacent, NOT in this issue: a plain `proc $name {x} {return $x}` factory (w/f2.tcl; body braced, no subst) also gets the same false W123 (real Tcl runs it). `detect_factory_shape` only recognises the subst template shape, so the retraction below does not cover it. There is a separate class-factory analogue (`record_parameterised_class_definitions`, handlers.rs:6907, driven by `load_time_call_arguments` 8716 and `resolve_parameterised_creation_name` 7315) that does the same job for oo::class creation inside the analyser walk; the same machinery could be extended to `proc` definers (registry `procedure_definition_words`, handlers.rs:2055) - that would fix f2 too and give go-to-def/arity on the child, but is a much larger change (needs a synthetic ProcDef with a non-source body span, which `all_procs` consumers such as `static_proc_body_falls_through` slice).

## (d) Smallest fix (drafted, NOT compiled - no cargo allowed)
Diff: /tmp/claude-0/s/288839587561/scratchpad/triage/2143.diff (worktree /home/user/wt-triage-diag at origin/rust, uncommitted). 50 lines, 2 files.
New `Analyser::settle_w123_materialised_procs(cu)` in analyser/diagnostics/unresolved.rs, called immediately before `settle_w123_widening(cu)` in diagnostics.rs:458. For each `unresolved_command_sites` entry (span, name): if `::name` is in `cu.ir_module.procedures` but not in `result.all_procs` (so it is a compiler-materialised child), and the call is either inside a definition body or textually after the factory call (`child.span.end()`, the span 9906d6af4 now sets), drop the site and its W123 diagnostic. Calls before the factory call keep W123 (tclsh agrees). Uses no command-name special case: it keys off the module's own procedure table.
Caveats to check when building: `Procedure.span` field name/type (ir.rs), `Span::end()`, borrow of `self.result` inside the `filter` closure (may need to collect first), and that the per-item/incremental path (`cu_override`) builds its unit through `specialise_factories` too (compilation_unit.rs:1437 does; unverified for the memoised unit). Namespaced callers: `register_synthesised` keys children as `::name` (or the literal absolute name), so only `::`-prefixed lookup is done; a call written `ns::port` is already skipped by W123 (qualified heads abstain).
Product-surface test (red then green): rust/tcl-cli/tests/cli.rs, new test beside `diag_resolves_literal_regex_arguments_and_flags` (cli.rs:718) using `diag_rows_in` (cli.rs:699): write e6.tcl, assert no W123 row for `port` at line 5, still a W214 row at (4,1), and in a second input assert W123 remains for `nosuch` and for a `port` call placed before `Configure port 8080`. Before the fix the first assertion is red. An LSP test would assert the same via publishDiagnostics (rust/tcl-lsp-server/tests/e2e); the CLI test is sufficient because both go through emit_cfg_ssa_diagnostics_with_cu.

## (e) Risks / churn
- Any test asserting W123 on a factory-child call (grep `specialise` / `subst -nocommands` in rust/tcl-compiler/src/analyser/diagnostics/tests.rs and fp/*.rs) will flip; I did not enumerate them (no cargo).
- The `unresolved_command_sites` consumers in tcl-lsp-server (lib.rs:6335, 22320) read the retained list; retaining consistency is why the diff edits both.
- Child still has no analyser-level ProcDef: hover/definition/arity (E002 arity for `port` with wrong arg count) on the call remain absent. The issue's "analyser learns the created command" is only partly met by this minimal fix.
- docs: docs/kcs/codes/ W123 page may want one sentence on materialised children; not checked.

## Could not determine
Whether the test suite has existing expectations for the W123 on factory children; whether the incremental (cu_override) unit contains the synthesised procs. Neither verified because no build was allowed.
