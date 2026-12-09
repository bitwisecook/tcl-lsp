# #2324 triage: computed command head inside `[...]` (`puts [$e configure]`)

Binary: /tmp/claude-0/s/288839587561/scratchpad/bin/tcl-2339 (tcl 0.1.0+g709c27f2.dirty). Code: clean worktree of origin/rust 6ece234d (/home/user/wt-triage-cg). No builds. Repro files: triage/t.tcl, t2.tcl, t3.tcl, t4.tcl.

## Verdict
Not a diagnostic bug and not a wrong rewrite. Only precision remains: the CFG treats a nested computed head more widely than the statement-level one, and neither level uses the receiver class that the analyser and taint pass already have. The issue body's premise ("at statement level the same head resolves") is stale: at statement level it is also an unseen call.

## (a) Reproduction on the prebuilt binary
1. Diagnostics resolve the receiver at both levels (so no diagnostic gap):
```
$ tcl-2339 diag t.tcl   # package require Tk; set e [ttk::entry .e]; puts [$e configure]; $e configure -text x; puts [$e bogus]; $e bogus
t.tcl:5:10: warning W001     Unknown subcommand 'bogus' for widget 'ttk::entry'
t.tcl:6:4:  warning W001     Unknown subcommand 'bogus' for widget 'ttk::entry'
```
`$e configure` (valid) is silent, nested or not; W307 (TclOO method check) never fires, even with `--enable W307`/`all` (the tracker comment that W307 fires is stale for this binary).
2. Optimiser (precision only): t4.tcl, procs with `set e [ttk::entry .e]; set v 1; X; puts $v`:
 - X = `$e configure -text x`   -> `puts $v` NOT folded
 - X = `puts [$e configure]`    -> `puts $v` NOT folded (identical)
 - X = `puts [$e bogus]`        -> same
 - control: `set v 1; ttk::entry .f; puts $v` -> folds to `puts 1` (the earlier "widget creation withdraws the frame" cause is fixed on this tree, also with `package require Tk` first); `puts [string length $v]; puts $v` folds.
 Command: `tcl-2339 opt t4.tcl` (3 rewrites only: q, q2 procs).
3. CFG shape (`tcl-2339 explore --text --no-colour --show cfg --source '...'`):
 - statement `$e configure -text x`: `call ${e} configure -text x` then `call <unseen-call>` (marker after host).
 - nested `puts [$e configure]`: `call <unseen-call>`, then `barrier embedded call runs an unreadable script at the global frame (<global-frame-script>)`, then `call puts [$e configure]` (marker and global barrier BEFORE host).
So nested is strictly wider: marker + global-frame barrier, vs marker alone.

## (b) Real Tcl/Tk
Could not check: no `wish`, `package require Tk` fails in tclsh8.6/9.0 here ("can't find package Tk"); Tk sources exist under /home/user/tcl-lsp/tmp/tk* but are unbuilt. Reasoning only: a Tk widget command is a C command (no new Tcl frame); callbacks (`invoke`, `validate`, bound -command/-validatecommand) are evaluated by Tk at global level, so a widget method cannot reach the caller's *local* frame via upvar 1/uplevel 1, but can write any global. Marker semantics ("callee may upvar/uplevel 1 into the frame") is therefore stronger than needed for a typed widget receiver, which is the precision loss.

## (c) Root cause
- Computed head = unseen, no receiver class: cfg_builder/mod.rs:928-955 `call_is_unseen`, `if !statement_has_literal_head(stmt) { return true; }` (line ~946). Test pinning it: cfg_builder/mod.rs ~6410-6440 `a_computed_head_is_an_unseen_call` and `the_marker_for_a_call_follows_it_and_states_no_name` (~6395).
- Nested computed head additionally trips the global-frame barrier: cfg_builder/mod.rs:1665-1676 `upvar_effects_from_commands` (`if head.literal().is_none() { combined.opaque_arguments = true; }`) and :1704-1716 `global_effects_from_commands` (`effects.opaque_global_frame = true`), consumed in `embedded_subst_extras` :1524 and turned into the `<global-frame-script>` barrier in `upvar_effect_statements` :1307-1352. Marker placement vs host: `embedded_subst_extras`/`embedded_reaches_unseen` :732.
- Why the receiver class is not used: the class facts are computed *from* the finished CFG (taint.rs:498 `LocalInstanceClasses`, `local_instance_classes(_with_initial)`, `unique_instance_class` taint.rs:437, position-keyed by statement start), so the CFG builder (which decides marker/barrier while building) cannot ask. The analyser's W001 path uses a separate whole-file, name-keyed map (analyser/diagnostics/widget_command.rs, `instance_classes`). The only compiler consumer of the positioned classes is the post-CFG enrichment in ssa.rs:2794/2879 `enrich_instance_option_defs*`, and it only visits `Statement::Call` heads, never a head nested in a `[...]` word, because a nested command is not a statement and carries no positioned receiver. That is the tracker's "shared positioned receiver effect is missing".

## (d) Smallest proposed fix (design only; no diff, because it needs a registry effect fact that does not exist yet)
1. Registry: describe, per widget instance method, whether it runs callbacks (global-frame script) vs none (e.g. `configure`, `cget`, `get` vs `invoke`, `validate`, `selection`), as data on the instance SubCommand (Traits/frame_effect descriptor), per the registry rule (no command-name tests in the compiler). `resolve_instance_invocation` (used at taint.rs:419, ssa.rs:2908) already returns the semantics to read it from.
2. CFG builder: when it emits `<unseen-call>` / `<global-frame-script>` for a computed head, record the head spelling, source offset of the nested command and its words on the marker statement.
3. A post-CFG pass beside ssa.rs `enrich_instance_option_defs_with_initial` (reuse `local_instance_classes_with_initial` + `unique_instance_class`): for each marker whose recorded head resolves to a unique instance class and a method with no-callback effect, delete the marker (and, for nested heads, the global barrier if it came only from typed heads); for callback-running methods replace the marker by the global-frame barrier only (locals stay precise). Statement-level and nested then share the one positioned lookup.
Product-surface test (red->green): `tcl opt` on t4.tcl `q4` and `q3` must output `puts 1` for `puts $v` (control `$e invoke` variant and `puts $::g` after `$e invoke` must NOT fold), plus a cfg test beside `a_computed_head_is_an_unseen_call` that a typed `$e configure` has no `<unseen-call>`. A cheaper partial that needs no registry change: make nested computed heads behave exactly like statement-level ones (drop the extra `<global-frame-script>` barrier for a computed head and keep only the marker at `upvar_effects_from_commands:1674` / `global_effects_from_commands:1713`) - but that is unsound for `[$cmd]` that runs `uplevel #0`, since the marker only models caller-frame reach; do not do it without the registry fact.

## (e) Risks / churn
- Soundness: `invoke`/`validate`/bound callbacks write globals (and `-textvariable` links); a typed receiver must still withdraw global facts for those methods. Class facts abstain on widened/colliding receivers (taint.rs:437), keep that.
- Tests to churn: cfg_builder::tests a_computed_head_is_an_unseen_call, the_marker_for_a_call_follows_it_and_states_no_name, the ed00c6ae7e marker-ordering test (not present on origin/rust; the later tracker commits c02a1743/ed00c6ae7e live on the `work` branch, not here), optimiser golden/snapshot tests that contain `$w ...` calls, tcl-cli value_transfers_cli.rs, docs/design/compiler/frame-effect-summaries.md and precision-limitations.md (locally modified by another process).
- Overlap: stay out of ssa.rs liveness and the W210 harvest; the new pass sits next to, not inside, those.
- Not determined: real Tk behaviour; whether widget *creation* inside a proc body/`[...]` still withdraws the frame under a supplied Tk provider (the `work`-branch note says it did; on this binary `ttk::entry .f; puts $v` folds without `package require`, and also with it); the `work` fixes themselves were not inspected (not in this repo).
