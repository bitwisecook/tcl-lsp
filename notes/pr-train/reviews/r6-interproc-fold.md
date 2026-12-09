# r6-interproc-fold

Base `origin/rust` c15ee09e0. Stacks: 2825→2839, 2814→2875 (reviewed later PR's own delta).
Nothing was built or run except tiny tclsh probes (noted where used).

## 2825 — Prove each statement completes before O103 reads an exit (#2390)
Verdict: **MERGE-AFTER-FIX** (or merge via 2839, which contains it)

Per-statement completion proof (`RunCompletion::unproven`) in the exit-reading SCCP run, which the seedless summary,
O103's re-run and transfer re-runs share. The fix is in the shared owner. The existence rung is now computed in both exit-reading runs.
The CLI regression goes through `tcl opt` with tclsh 8.4–9.1.

- should-fix: `value_transfer.rs` `LatticeDriver::link_completes`. The "other" name is only checked for `!contains("::")`.
  An element-like other name is accepted. Probe on tclsh 8.4/8.6/9.0:
  `set a 1; proc p {} {upvar 1 a(1) v; return ok}; p` raises `can't access "a(1)": variable isn't array`.
  The same holds for `upvar #0 g(k) v` when `::g` is a scalar.
  Scenario, not run end to end: `proc b {m} {upvar 1 $m v; return 5}; proc p {} {set n 1; b n(1); return 7}; puts [p]`.
  This may fold to `puts 7` where tclsh raises. Fix: refuse an other name containing `(` unless the caller place is proved
  unbound or an array.
- nit: `interprocedural.rs` `materialise_summaries`. The `NotRun` arm demotes to `NoValue` only on `completes == Some(&false)`.
  A procedure missing from `completes` keeps its shape answer. It is probably unreachable, but `!= Some(&true)` is the safe spelling.
- nit: `NormalProof::record` accepts `defines_exactly` as completion proof. It relies on every route that defines exactly
  also having checked arity and raises. That is plausible, but no test pins it with a wrong-arity call (e.g. `set x 1 2`).

## 2839 — Fold no command substitution that leaves its script (#2394)
Verdict: **MERGE** (with 2825, after 2825's fix)

Own delta: `route_literal` and `fold_cmd_subst_routes` fold only `CompletionOutcome::is_normal()`. This is the existing
completion contract in its owners. The `[return` text-prefix test `returns_from_a_substitution` is removed, which is correct
only on top of 2825's proof. Eight-shape CLI regression.
- No findings beyond 2825's. A complexity-guarded procedure falls back to `ProcSummary::completes`, whose walk rejects a
  registry command that declares a non-normal completion, so removing the prefix test is covered there too. Checked by reading `completion.rs`.

## 2850 — Seed a parameter with what its caller passes; frozen loops (#2386)
Verdict: **MERGE-AFTER-FIX** (test surface must survive 2884)

The decoding is right and sits at the shared decoder: `received_arguments` goes through `effective_invocation_word`.
An expansion becomes `IndirectArgs::Unknowable`, which maps to `record_opaque_caller`. The frozen-loop may-defs are added
ahead of the condition and barrier (`push_frozen_loop_script_effects`), reusing `opaque_script_effects` as `catch` does.
- blocker (cross-PR with 2884): `value_transfers_cli.rs::opt_seeds_parameters_with_what_the_callee_receives` drives
  single-input `tcl opt`. Under 2884, single-input `tcl opt` never seeds.
  - The `kept` control (`assert!(optimised.contains("return kept"))`) then fails.
  - Every frozen and seeded case becomes vacuous: no seed means nothing to get wrong.
  - With 2884 there is no CLI rewrite surface that seeds at all, since `tcl opt` with several inputs also declines.
  - Whichever lands second must move this test to a closed-world surface: a `build_closed_world` compiler test plus a
    tclsh run of the rewrite, or the editor project e2e.
- should-fix (cross-PR with 2872): `unit_scope.rs::received_arguments` decodes with the document's `config.escapes` only.
  Under 2872's release-less `tcl` profile, `p "\x41424344"` seeds one release's reading: 8.4/8.5 read 1 char, 8.6+ read 7.
  2872 makes `call_arguments` and `literal_value` decline such words (`escapes_read_apart`), but this seeding decoder does not.
  It is reachable in the closed world (editor project or multi-input `tcl diag`) after 2884.
- nit: if `tokens` is absent or out of step, the fallback in `received_arguments` treats any word with `\ " { $ [` as
  unknown. That is fine and conservative.

## 2884 — Seed no parameter from a file's own calls without a host view (#2134)
Verdict: **MERGE-AFTER-FIX** (coordinate with 2850)

`UnitCallerView::declines_seeding` now reads `!has_cross_file_evidence || UNBOUNDABLE`, a one-line gate in the shared
owner, so codegen's native-integer proof also loses the unit's own seed. Tests whose subject is seeding move to
`build_closed_world`, `analyse_whole_program` and similar helpers. The CLI regression uses a later caller and tclsh 8.4–9.1.
- blocker (cross-PR): it breaks 2850's CLI test, as described under 2850.
- should-fix (design): `tcl opt` and `tcl minify` now never seed. That includes a file that really is the whole program
  (`tclsh main.tcl`). The samples lose O100 folds (`passthrough`). No opt-in exists, such as a `--whole-program` flag that
  passes `Some(&empty)`. Consider adding one, or record the loss in the O100 KCS page as a deliberate limit.
- should-fix (residual, acknowledged in the PR): `native_integer_proof`'s `BindingSafeDirectCaller` path still trusts
  the unit's own call sites for a variable operand. That is the same unsoundness class in codegen. It needs a tracked follow-up.
- nit: samples and README are regenerated here, and 2866 and 2872 also regenerate the same `samples/optimiser/profile_*.tcl`.
  The integration branch must regenerate once after all three land.

## 2888 — Know the procedure a factory call materialises (#2143)
Verdict: **MERGE-AFTER-FIX** (minor)

`settle_w123_materialised_procs` retracts W123 for a call to a `cu.ir_module.procedures` child unknown to `all_procs`.
It requires the call to be inside a body, or textually after the factory call, and `fact_live_for_call` to hold. Math
functions are excluded. Tests go through `tcl diag` and LSP e2e.
- should-fix (design): this is a consumer-side post-filter on W123. The walk's `all_procs` still does not know the child,
  so other consumers of "known procs" do not see it either: arity checks on `port`, hover, definition and completion.
  Feeding materialised children into the known-procedure fact would fix W123 and the rest together. This is acceptable as
  a first step if tracked.
- nit: a factory call inside a top-level `if` that is not taken still materialises. A later call loses W123 although it
  may fail. This matches how a `proc` defined under `if` is treated today.
- nit: the second commit is titled "WIP #2143 review: …". Squash or retitle it before merge.
- nit: the linear `command_invocations.iter().find` runs once per unresolved site, which is O(n·m). That is fine at current sizes.

## 2878 — Count a substituted read outside the frame as impure (#2332)
Verdict: **MERGE**

`note_outer_reads` reuses the statement-read owner (`ssa::uses_of_classified`, minus `Quoted`) and adds the
`if`/`for`/`while`/`foreach` words that the flow graph owns. It recurses through `ir_helpers::nested_bodies`, bounded by
`MAX_INTERPROCEDURAL_WALK_DEPTH`. `global_aliases` already includes `upvar #0` targets: `global_alias_names` handles alias
pairs. A CLI tclsh regression and an explore JSON test are included.
- nit (unverified): a read through a level-1 `upvar` alias (`upvar 1 $n v; return $v`) is not counted as an outer read.
  A caller-frame trace would then be skipped by an O103 fold. This is outside the issue's scope, so file it as a follow-up if wanted.
- nit: this is a second full body walk after `scan_script`. It could fold into `scan_script`, but that is not required.

## 2866 — Count every O122 self-call; keep the loop body's bytes (#2118)
Verdict: **MERGE**

The count now uses the shared substitution walk (`command_substitutions_in_surfaces_with_replay`,
`expression_command_substitutions_with_replay`). It takes `max` with a lexical lower bound (`command_start_mentions`), so
it can only over-count, which refuses the conversion. The emitter keeps the body byte for byte and opens `while {1} {` on
the `proc` line, so multi-line literals are no longer re-indented. A CLI tclsh test is included.
- nit: `ctx.registry.unwrap_or_else(default_registry)` appears in two places, which could be one helper on `PassContext`.
- nit: samples regeneration overlaps with 2872 and 2884 (see Order).

## 2872 — Fold only what every release agrees on under a release-less profile (#2431 #2373 #2234)
Verdict: **MERGE-AFTER-FIX** (minor)

- `DialectProfile::release_ladder` lives in the dialect owner.
- Both expression engines run under every release's `FoldPolicy` and compare results and state.
- `ConstSubstCtx::every_release_has` checks the command and subcommand windows on every rung of the ladder.
- `escapes_read_apart` declines words whose escapes decode differently across releases.
- `tcl opt` and `tcl minify` now default to the release-less profile instead of `tcl8.6` (`rewrite_dialect`).

Witness table matches tclsh. The CLI regression runs both `--dialect tcl` and no dialect.
- should-fix: `proven_word_value`, `proven_return_word_value`, `proven_substituted_word_value` and `summary_steps` pass
  `profile: None` to `call_arguments`, so escape divergence is ignored there. Their consumers are diagnostics, hover and
  inlay hints, not rewrites. Under `tcl` they can still state a value that 8.4/8.5 read differently.
- should-fix (cross-PR): 2850's seeding decoder ignores `escapes_read_apart` (see 2850).
- nit: switching the default rewrite dialect is a user-visible behaviour change: fewer folds with no dialect. It needs a
  CHANGELOG/KCS note beyond `value-evaluation.md`.

## 2855 — Keep computed non-ASCII values out of source a release reads by locale (#2248)
Verdict: **MERGE-AFTER-FIX** (design)

`TclVersion::reads_source_as_utf8` is now the single release fact, and `TargetSemantics::source_utf8` reads it.
`run_passes` then drops every ConstantFolding rewrite (with its group) whose replacement is non-ASCII when
`!source_utf8`. That covers 8.4–8.6 and release-less `tcl`. A CLI test runs under `LC_ALL=C` on every tclsh.
- should-fix (design): the guard is a post-filter on replacement text in `optimiser/mod.rs`, not at the owner that writes
  a value into source. A third guard now exists for one axis:
  - `const_subst::route_literal` refuses non-ASCII under every target.
  - `const_ops.rs:666` refuses non-ASCII input when `!source_utf8`.
  - 2872's `escapes_read_apart` covers input escapes.

  The checks should be consolidated in `TargetSemantics`, through a "may this value be written back" query used by the
  literal writer. Otherwise any rewrite path outside `run_passes` escapes the guard.
- nit: it over-drops a non-ASCII value copied verbatim from source, such as O100 on `set s "é"; puts $s`, which is safe
  on 8.x because the bytes round-trip. The PR acknowledges this.

## 2814 — Compile a braced `[expr {…}]` command word inline in procedures (#2490)
Verdict: **MERGE**

C's `atCmdStart` rule (`begin_nested_compiled_command`) and the fold failure compiled to `push msg; push opts; syntax +1 0`
are both confirmed with tclsh 8.6 `disassemble`. Probe: `list [expr {1/0}] [expr {1.0/0}]`. It gives no startCommand at
pc 0 for commands 1 and 2, and `1/0` compiles to `syntax`. `1.0/0` is folded to `Inf` by C. Here it is left to run, with
the same behaviour but different bytes. Fixtures hold captured 8.5–9.1 disassembly.
- nit: the `pack_eval` mathfunc-denial change is an unrelated side fix in the same PR. Fine, but call it out in the description.

## 2875 — Compile the codegen corpus as tclsh does, gated per release (#2545)
Verdict: **MERGE** (after 2814)

Own delta:
- 8.6+ compaction (`compacts_hazard_free_bytecode`, `COMPACTION_HAZARDS` after `IsCompactibleCompileEnv`).
- Top-level `foreach`/`lmap` is invoked.
- The `array` ensemble is handled, plus a registry stamp for `array exists` (8.6) and the 9.1 tailcall namespace push.
- Checked-in tclsh references with a `mismatches.txt` pin that fails when a pinned case starts matching.
- nit: C compacts only when `Tcl_GetParent(interp)==NULL && !Tcl_LimitTypeEnabled(COMMANDS|TIME)`
  (`tmp/tcl8.6.18/generic/tclCompile.c:830`). This compactor ignores both conditions. VM command budgets are charged at
  dispatch (`interp.rs` `charge_command`), not at `START_CMD`, so no budget bypass was found. Bytecode for child or
  limited interps will still differ from C.
- nit: the release facts (`tailcall_pushes_namespace`, `has_array_ensemble`, `compacts_hazard_free_bytecode`) are in
  `version.rs`, as is 2855's `reads_source_as_utf8`. There is no textual conflict (checked with merge-tree).

## Cohesion

- **2850 vs 2884 are consistent and orthogonal.** 2884 gates *whether* a unit may seed: only with a host view. 2850
  fixes *what* a seed holds: the decoded value, and no seed through a frozen loop. Semantically they compose in either
  order, with 2850's fix applying inside 2884's closed world. The conflict is in tests. 2850's only product-surface
  regression is single-input `tcl opt`, which 2884 makes non-seeding, so its `kept` control goes red and the rest go
  vacuous. The textual conflict in `kcs-optimisation-o100-constant-propagation.md` (2850/2855/2884 each add a safety
  bullet at the same spot) is trivial.
- **2872 vs 2855 are consistent.** Both treat the release-less profile as the conservative intersection.
  `TargetSemantics::of(tcl).source_utf8` is false because the release is `None`, which matches the ladder containing
  8.4–8.6. They compose in either order with no shared lines. There are now three guards for "how a release reads
  source text": `route_literal` ASCII, 2855's post-filter, and 2872's `escapes_read_apart`. They live in three places, so
  one `TargetSemantics` query should replace them in a follow-up.
- 2850's `received_arguments` and 2872's `call_arguments`/`ArgWord::of_token` are two decoders of "what a call
  passes". Only 2872's knows about the release ladder. They should share one owner, or 2850 must call `escapes_read_apart`.
- 2825's description assigns its leftover differential cases to 2850 (quoted-argument seed) and 2884 (#2134), and 2878's
  remaining case to 2825. These are complementary: each closes a different hole in the same O100/O103 surface.
- 2878 (purity) and 2825 (completion) are separate facts in `interprocedural.rs` with no overlap in their changes.
  Both are needed for O103 soundness.
- Textual conflicts (from `git merge-tree`):
  - `value_transfers_cli.rs` tail appends: 2839/2850/2855/2872.
  - The O129 KCS page: 2839/2855.
  - The O100 KCS page: 2850/2855/2884.

  All are append-adjacent and trivial. The samples (`profile_*.tcl`, README) touched by 2866, 2872 and 2884 merge
  cleanly but must be regenerated together.

## Order

1. 2825 → 2839 (stack; merging 2839 brings both). Fix the `link_completes` element-name case first.
2. 2878 (independent; after 2825 is nicer since its remaining differential case is 2825's).
3. 2850, then 2884. 2884 rebases and converts 2850's `opt_seeds_parameters_with_what_the_callee_receives` to a
   closed-world surface along with its other 37 tests. The reverse order works too, but then 2850 must do that conversion.
4. 2872 and 2855 in either order. Then patch 2850's `received_arguments` to honour `escapes_read_apart`.
5. 2866 (independent). Regenerate `samples/optimiser` once after 2866, 2872 and 2884.
6. 2888 (independent).
7. 2814 → 2875 (stack).
