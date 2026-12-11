# Open-PR merge train and structural components (2026-12-09)

This note covers the 81 open PRs into `rust` as of `c15ee09e0`. It gives the merge order, each PR's verdict, and the shared components that several PRs each reinvented and that should be lifted into one owner.

Evidence:
- **Integration branch.** All 79 non-draft PRs were merged in the order below onto `c15ee09e0`. Every conflict resolution is in [integration-resolutions.md](integration-resolutions.md). `cargo check --workspace --all-targets` is clean after one structural fix (S9). The full workspace test run is recorded at the end of this note.
- **Reviews.** One review per area, all read-only (code reading plus tclsh 8.4–9.1 probes): [reviews/](reviews/). Each finding carries a file:line and a failure scenario.

Auto-merge was switched off on all PRs (24 had it on). Re-enable a PR's auto-merge only when it is next in the train.

## Rules for the train

1. Required checks are not strict, so a PR needs `rust` merged in only when it conflicts textually. After merging `rust` in, regenerate:
   - `docs/generated/value-transfers.md` (`cargo xtask value-transfers`)
   - `docs/generated/registry-axes.md` (`cargo xtask registry-axes`)

   Many PRs regenerate both.
2. Most textual conflicts are adjacent appends at the end of `rust/tcl-cli/tests/value_transfers_cli.rs` and `cli.rs`. Keep both sides.
3. Stacks: land the base first, then merge `rust` into the stacked PR so its diff shrinks to its own change. Merge stacked PRs through GitHub, not by hand.
   - #2813 → #2861
   - #2814 → #2875
   - #2818 → #2882
   - #2825 → #2839
   - #2868 → #2883
   - #2836 → #2889: close #2836, it is superseded. #2835 shares only the serde lockfile commit with #2836/#2889 and is not part of this stack

## Verdicts and order

### Close
- **#2835:** superseded by #2830. Its serde bump also rides in #2836/#2889, already on rust via #2821.
- **#2836:** superseded by #2889, which contains it and replaces its skip list with one W105 owner.

### Hold (not in this train)
- **#2779 (draft).**
  - It conflicts with `rust` in `tcl-bytecode/src/lib.rs`, and in `tcl-vm/src/value.rs` the conflict is semantic, against the #2484 double read-back.
  - It bundles all-dialect VM and codegen changes with no bytecode-compare evidence.
  - Its BIG-IP claims have no files under `evidence/bigip/questions/`.
  - Split it.
- **#2787 (draft).**
  - About 60k of its lines are raw appliance logs and captures, including lab hostnames and addresses, under `scripts/dev/bigip-probes/results/`.
  - Trim it, and split it into REST client, profiler and estate design.

### Wave 1: merge as they are
The order inside the wave only minimises re-merges.
1. Tooling:
   - #2810
   - #2862, then run `cargo xtask registry-axes --check`. All 36 `.rs` files added by open PRs already pass its header rule.
   - #2830
   - #2819, #2874, #2857, #2837, #2880, #2886, #2816
2. Shared types first:
   - #2828, which adds `NamespaceTransition::Import.force`
   - #2840, which adds new required fields on `Procedure` and `LatticeRequest`
3. Engines:
   - #2831, #2846, #2820, #2834, #2851, #2800, #2817, #2829, #2876
   - #2818, then #2882
   - #2813
4. Compiler:
   - #2852, #2860, #2869, #2856, #2867, #2870
   - #2832, #2863, #2871, #2885, #2873
   - #2847, #2858, #2812, #2824, #2854, #2877, then #2868
   - #2878, #2866, #2814, then #2875
5. LSP:
   - #2797, #2838

### Wave 2: merge after the fix named in the PR comment

| PR | Fix before merge | Needs first |
|---|---|---|
| #2853 | **Blocker.** Bump the single-root identity counts: `editors/vscode/test-partitions.json` and `scripts/dev/verify-vscode-test-results.mjs:37-38,159` (979 → 980 identities, 979 passed). | — |
| #2861 | `LREPLACE4` (exec.rs, about :4188) splices with no release gate, so `[lreplace {a b c} 5 6 x]` under 8.4/8.5 still returns `a b c x`. List `reads_as_c_int`/`reads_as_wide` in the contract. | #2813 |
| #2842 | Take the single `class_check(class, s, strict, release)` signature (S2). | #2861 |
| #2815 | The extra lookup on every successful array-element read contradicts "success paths unchanged". Snapshot only when a trace can fire. Confirm the 8.4 `incr n abc` order with #2861. | #2833, #2861 |
| #2833 | Add test rows for vendor pins (f5-irules, cadence) that fall back to the engine's whole table. Decide whether host broadening may admit Tcl 9 subcommands on an 8.4 VM; runtime/rust has no broadening. | — |
| #2859 | Hold cadence-eda-tcl out of the 8.4 low-byte rule, as F5 is. Check SpecTcl studio parity for `var_syntax`. Use the 8.4 name rule in `scan_var_ref_at`/`parse_fault_at`. | #2817 |
| #2849 | Take the one array-index scanner (S9), and in `scope.rs` find the `(` with `bare_var_name_end(.., var_syntax)`. | #2859 |
| #2843 | Contract rows for `Encoding`, `TableEncoding`, `names`, `resolve_encoding`. Wire the generator's `--check` into a gate. | — |
| #2811 | Use the one namespace-exports owner (S22), ordered by load order, not byte offset. | — |
| #2825 / #2839 | `link_completes` accepts an element-like upvar target `a(1)` that raises `variable isn't array` on a scalar, so O103 may fold it. | #2825 before #2839 |
| #2850 + #2884 | Their tests clash: #2884 stops single-file `tcl opt` seeding, so #2850's only end-to-end test checks nothing. Whichever lands second moves #2850's test to a whole-program surface. #2850's `received_arguments` must call #2872's `escapes_read_apart`. #2884 needs an opt-in for whole-program files. | #2872 |
| #2872 | The `proven_*_word_value` / `summary_steps` paths pass `profile: None`. Its new `call_arguments` profile parameter also has to reach #2865's template-plan call, which does not compile without it. Add a changelog/KCS note for the changed default dialect. | #2865 |
| #2855 | Move the non-ASCII guard to where values are written back (S3), or record it as the third guard pending S3. | — |
| #2888 | Drop the "WIP" commit title. Make the materialised proc known to arity, hover and completion, not only to a post-filtered W123. | — |
| #2864 | `${ns}::rename` with `ns ""` is `::rename`. Exempt only tails that are not binding-mutating registry commands, or drop the "never" claim from the contract. | #2870 (same doc paragraph) |
| #2881 | **Unsound.** An unseen command may `uplevel 1 {trace add variable …}`, so `proc p {} {foo; set f 0; set f 1}` loses `set f 0` under O109. Use the sound unseen-effects policy for rewrites (S12). | #2852 (shared `store_is_seen_elsewhere`) |
| #2879 | `ir_helpers::computed_key_array` duplicates `existence_query::computed_element_base` and disagrees with it on `::env($k)`/`ns::a($k)`. Reuse the existing helper (S14). | — |
| #2827 | The fourth guard exemption (helpers.rs:528, the may-defs loop) misses the "unless Unbound" check. | — |
| #2845 | Reattach the `arrays_with_possible_defaults` doc comment (dataflow.rs:3422). Share the literal-key helper (S14). | — |
| #2841 | The computed-key getter `set a($k)` still records no read. | #2879 |
| #2887 | `var_scoping.rs:49` still matches the command name `namespace upvar`. Read the role instead. | — |
| #2883 | The stub rule lives only in `SubstitutionRoutes`' `trusted`. Move it to the trust check every driver uses. | #2868, #2877 |
| #2865 | Takes #2872's profile argument (see above). | #2824 |
| #2889 | Merge `rust` in and regenerate the value-transfers doc. | close #2836 |
| #2844 | Text-occurrence counting (interp_existence.rs:127,198) also counts comments and strings. Prefer #2858's `EagerInvocations` over its own `CallGraph` (S19). | #2858 |
| #2826 / #2848 | Land their BIG-IP evidence on `rust` under `evidence/` with or before them. | evidence PR |

## Structural components to lift

"Before merge" means the train should not grow another copy. "Follow-up" means it gets a tracked issue after the train.

| # | Component | Owner (proposed) | PRs that reinvent it | When |
|---|---|---|---|---|
| S1 | Per-release numeric reads: C int, wide, strtol prefix, out-of-range double, `INT64_MIN` spelling, held value | `tcl_syntax::number::reads` — one `NumberRead { release }` | #2813 `read_c_int`; #2861 `reads_as_c_int`/`reads_as_wide`/`scan_c_long_prefix`/`incr_refused_operand`; #2818 `refused_range_double`; #2882 `print_wide`/`held_*` | contract rows before merge; type as follow-up |
| S2 | Character units per release: class tests, glob units, reverse, F5 model | `tcl_syntax::text::UnitReader`; `class_check(class, s, strict, release)` derives numbers and model from the release | #2842, #2861, #2826 | signature before merge (integration branch already unified); reader follow-up |
| S3 | What a target reads from source: encoding, non-ASCII, escapes read apart under a release-less profile | one `TargetSemantics` query on the dialect profile | #2855 guard, #2872 `escapes_read_apart`, #2850 `received_arguments`, `route_literal`, `const_ops.rs` | #2850 calls `escapes_read_apart` before merge; query as follow-up |
| S4 | Release error codes and variable-miss classification | `tcl_cmd_core` `CmdError` → completion with release gating (`TclVersion::release_error_code`); `tcl_cmd_core::var::classify_miss` over a store trait | #2813, #2861, #2815 (VM only; runtime/rust skips) | check runtime/rust's `TCL MEMORY` on 8.5 before merge; rest follow-up |
| S5 | Option tables | derive or drift-check against the registry's `OptionSpec` | #2876, #2829, existing switch/regsub/exec tables | drift test with #2876 |
| S6 | Subcommand availability gate | one generic gate in `tcl_registry::model` (today copied for `&str` and `&[u8]`) | #2833 | follow-up |
| S7 | Namespace-event guard domains | `tcl_runtime_api::guard::GuardManager` with a `NamespaceEvent` enum | #2851 | follow-up |
| S8 | Parse-fault frame end | `ParseFault::frame_end(release)` in tcl-lexer | #2817: three derivations of the term | follow-up |
| S9 | Variable-name and array-index scanning | `tcl_lexer::ranges` as the only scanner; `VarSyntax` methods replace the `== Tcl84` comparisons; one `scan_array_index_observed(.., var_syntax, observe)` | #2859, #2849, #2817, minify, expr lexer | index scanner before merge (separately, #2849 and #2859 do not compile together); rest follow-up |
| S10 | NUL stored as C0 80 | `tcl_syntax::utf::{stored_form, restore_nuls}` | #2834 and the C shim's `encode_text`/`decode_bytes` | fold into #2834 or follow-up |
| S11 | Interpreter pin inheritance; "tk is special" | `Vm::inherit_pin`; `DocumentEnvironment::runtime_profile()` | #2820 and the child interp; #2831 and #2833 | follow-up |
| S12 | Code the module cannot see | one `UnseenEffects` fact per `FunctionUnit`, each consumer choosing a lenient (diagnostic) or sound (rewrite) policy | #2871 `unseen_call_before`, #2881 `StoreObservers`, #2885 `dynamic_names`, #2864 computed heads, #2884 host view | #2881 fix before merge; fact as follow-up |
| S13 | W210 read verdict | one function over `FunctionUnit::existence` | #2827, #2845, #2863, #2871, #2885 | follow-up |
| S14 | Element-key classification (literal, computed, not an element) | `ElementKey` in `tcl-syntax::naming` | #2845 `literal_element`, #2879 `computed_key_array`, `computed_element_base`, #2841's getter | #2879 reuses rather than adds a third, before merge |
| S15 | upvar pairing | derive from #2887's `VarCell`/`VarWrite` roles in `upvar_info` and `dynamic_names` | #2887 | follow-up |
| S16 | Who a command head is: rebound, unknown, stubbed, ensemble implementation, nested heads | `ModuleCommandBindings` plus one head resolver in `crate::realm`, used by statement and embedded walks; one ensemble-implementation seed in `EffectiveRegistrySemantics` | #2828, #2840, #2864, #2867, #2870 (two copied projections, nested ensembles unmapped), #2812 `NestedHeads`, #2883, #2865, #2889 | stub rule in every driver (#2883) and the shared seed for #2867/#2870 at merge; resolver follow-up |
| S17 | Who observes a store | `optimiser::StoreObservers` (#2881) owns root-frame peers (#2852), `alias_observed_vars` (#2869) and `store_observed_outside_ssa`; `VarObservability` includes root-frame peers | #2852 (peers added by hand to five sets), #2869, #2881 | peer check into `StoreObservers` at merge (done on the integration branch); rest follow-up |
| S18 | Reading a command substitution where it sits | one helper in `value_transfer` over `ir_helpers::EvaluatedCommandSubstitutions` | #2865 `template_plans_in`, #2883 `SubstitutionRoutes::evaluate`, #2856, #2869 | follow-up |
| S19 | Load-time call order ("has this proc run by offset X") | `interprocedural::eager::EagerInvocations` | #2844 `CallGraph` and text scan, #2858 | preferably #2844 before merge |
| S20 | Loop facts | one per-loop view in `analyser/diagnostics/dataflow.rs` | #2824, #2854, #2868 (consistent today) | follow-up |
| S21 | Queue during the walk, decide after | one deferred queue in `analyser/state.rs` | #2844 W140, W304, loop candidates | follow-up |
| S22 | Namespace exports in force | one owner shared by `ensemble_exports.rs:exported_procs` and `namespace_import.rs:exports_in_effect` | #2811 adds a third copy | before #2811 merges |
| S23 | Pack identity | `PackIdentity` on `PackFile` | #2819 link spelling, #2837 set key | follow-up |
| S24 | Document stubs | `DocumentStubs` + `DocumentCommandSurface`; fold `scan_source_for_stubs` and `document_stub_declarations` into it | #2880, #2886 | follow-up |
| S25 | Registry facts kept in step by hand | derive `CREATES_SCOPE_ALIAS` from `alias_frame`; generate the harness prefix list from `expr_grammar` | #2816, #2848 | follow-up |
| S26 | A body's execution namespace | `BodyUnit::execution_namespace` | #2840's leftover name-derived helpers | follow-up |

## Status at `rust` fdac253532 (2026-12-11)

The train is complete. Every PR in waves 1–3 has merged, and #2835/#2836 are closed. Of the PRs this note covers, only the held drafts #2779 and #2787 are open.

Structural components merged as their own PRs:

| Component | PR | Merge |
| --- | --- | --- |
| S3 TargetSemantics | #2905 | fdac253532 |
| S5 option tables checked against the registry | #2901 | 1692c2c857 |
| S9 one variable-name and array-index scanner | #2900 | 0798d7753a |
| S12 UnseenEffects (Sound/Lenient) | #2898 | 3c969133f9 |
| S13 one W210 read verdict | #2906 | edb9cd77ed |
| S16 one head resolver (`HeadVerdict`) | #2897 | c854adf044 |
| S17 one StoreObservers owner | #2903 | 35b51d4503 |
| S18 one command-substitution reader | #2904 | 5e7e403a6d |
| S22 one namespace-exports owner | #2902 | 43e80eebbb |

Follow-ups still open. A named type on `rust` means the owner exists but the listed copies may not all use it yet:

- S1 `NumberRead`: no owner type yet.
- S2 `UnitReader`: no owner type yet. `class_check` is unified in `tcl-cmd-core/src/string_is.rs`.
- S4 `classify_miss`: no shared owner yet.
- S6 subcommand availability gate.
- S7 `NamespaceEvent` guard domains.
- S8 `ParseFault::frame_end`.
- S10 `stored_form`: exists in `tcl-syntax/src/utf.rs`. Check that the C shim uses it.
- S11 `inherit_pin`: exists in `tcl-vm`. `runtime_profile()` is still to do.
- S14 `ElementKey`: exists in `tcl-compiler/src/existence_query.rs`, not in `tcl-syntax::naming`.
- S15 upvar pairing.
- S19 `EagerInvocations`: exists. Check that #2844's `CallGraph` is retired.
- S20 per-loop facts.
- S21 deferred queue.
- S23 `PackIdentity`.
- S24 `DocumentStubs`: exists in `analyser/utils.rs`. `DocumentCommandSurface` fold still to do.
- S25 derived registry facts.
- S26 `BodyUnit::execution_namespace`.
