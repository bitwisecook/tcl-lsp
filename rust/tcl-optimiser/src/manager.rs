// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Top-level optimiser orchestration.
//!
//! Orchestration is implicit in the layered pipeline:
//! [`CompilationUnit::build_for`] runs the analyses,
//! [`build_interprocedural_analysis`] builds the summaries, and
//! [`super::run_passes`] dispatches each pass. The thin façade
//! below is a single entry point that plumbs these together, runs
//! every pass in default order, and then applies the overlap-aware
//! selection filter from [`super::helpers::select`].
//!
//! Callers that need a single `optimise(source)` one-shot call
//! use [`optimise`] / [`optimise_with_dialect`]. Callers that
//! want full control (custom pass ordering, pre-populated
//! `PassContext` scratch state) stay on
//! [`super::run_passes`] directly.

use tcl_core_types::DiagCode;
use tcl_registry::facts::FactView;

use tcl_unit::api::CompilationUnit;

use super::elimination::DeadStore;
use super::helpers::select::select_non_overlapping;
use super::helpers::spans::{line_delete_span, original_statement_rewrite_span_in};
use super::helpers::var_refs::{bareword_occurrences, count_var_refs};
use super::{Optimisation, PassContext, PassId, run_passes};
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::variable_bindings::FunctionSourceTokens;

/// Build a [`CompilationUnit`] for `source`, run every
/// optimiser pass in canonical order, and return the overlap-
/// free set of [`Optimisation`] suggestions.
///
/// Equivalent to [`optimise_with_dialect`] with `dialect = None`.
#[must_use]
pub fn optimise(source: &str, registry: FactView<'_>) -> Vec<Optimisation> {
    optimise_with_dialect(source, registry, None)
}

/// Build a [`CompilationUnit`] for `source`, populate
/// interprocedural summaries, and run every pass in
/// [`PassId::all()`] order — then deduplicate via
/// [`select_non_overlapping`].
#[must_use]
pub fn optimise_with_dialect(
    source: &str,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> Vec<Optimisation> {
    let profile = match dialect {
        Some(profile) => profile,
        None => tcl_dialect::DialectProfile::plain_tcl(),
    };
    let cu = CompilationUnit::build_for_profile(source, registry, false, profile)
        .with_interprocedural(registry, dialect);
    optimise_unit(&cu, registry, dialect)
}

/// Run every pass over an **already-built** [`CompilationUnit`] (one carrying
/// its interprocedural summary) and return the overlap-resolved optimisations.
///
/// This is the rebuild-free core of [`optimise_with_dialect`]: callers that have
/// already constructed a `CompilationUnit` (e.g. the LSP diagnostics path, which
/// also runs `compiler_checks::run_all_checks` over the same unit) share it
/// instead of lowering the source a second time.
#[must_use]
pub fn optimise_unit(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> Vec<Optimisation> {
    let raw = optimise_unit_raw_report(cu, registry, dialect);
    finalise_original_optimiser_report(&raw, cu, registry, dialect)
}

/// The total ordering key used to canonicalise the optimisation set before
/// overlap arbitration and group renumbering — the determinism chokepoint that
/// makes the surviving set, its order, and group numbering byte-identical given
/// an equal `CompilationUnit` (the precondition for salsa early-cutoff on
/// `compiler_check_diagnostics`, and for the per-procedure optimiser memo: the
/// rebased per-proc raw set sorts into the same order the whole-module run does).
///
/// The message is presentation and comes last: it only orders candidates whose
/// span, code, replacement and hint flag already agree, so rewording a pass can
/// never change which replacement wins overlap arbitration.
fn sort_optimisations(opts: &mut [Optimisation]) {
    opts.sort_by(|a, b| {
        (
            a.span.start(),
            a.span.end(),
            &a.code,
            &a.replacement,
            a.hint_only,
            &a.message,
        )
            .cmp(&(
                b.span.start(),
                b.span.end(),
                &b.code,
                &b.replacement,
                b.hint_only,
                &b.message,
            ))
    });
}

/// Build a [`PassContext`] wired the way every production entry point below
/// needs it: `registry` (place-bridge / purity resolution), `ir_module`
/// (the whole-module trace facts — `traced_commands` / `has_dynamic_trace`
/// / `traced_variables` / `has_dynamic_variable_trace` — without this the
/// O127 store-to-load-forwarding trace-purity gate and the O102
/// load-forwarding variable-trace gate silently see an empty/false default
/// and never actually block on a real trace), and `command_mutations` (the
/// whole-module builtin-fold trust gate, O129/O116/O118 — without this a
/// renamed/redefined builtin, e.g. `rename string {}; [string length …]`,
/// still gets const-folded with its original semantics, a silent
/// miscompile). Every production entry point shares this context builder.
pub(crate) fn build_pass_context<'a>(
    cu: &'a CompilationUnit,
    registry: FactView<'a>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> PassContext<'a> {
    let ia = cu.interproc.clone().unwrap_or_default();
    let mut ctx = PassContext::with_dialect(&cu.source, ia, dialect);
    ctx.registry = Some(registry);
    ctx.ir_module = Some(&cu.ir_module);
    ctx.command_mutations.clone_from(&cu.command_mutations);
    // This is a conservative whole-unit safety fact. Several source-walking
    // passes run before elimination and cannot recover the current handler
    // from a nested script, so protecting the union is sound; handler-local
    // refinement remains elimination's concern.
    ctx.cross_event_vars = cu
        .connection_scope
        .as_ref()
        .map_or_default(tcl_unit::connection_scope::ConnectionScope::source_names);
    ctx
}

/// The first half of [`optimise_unit`]: run every pass over the built unit and
/// return the **canonicalised raw** optimisation set, before overlap selection
/// / const-dead-store coupling / group renumbering — that whole-module tail is
/// [`finalise_optimisations`].
///
/// Split out so the per-procedure optimiser memo can run this half on a
/// **single-procedure offset-0** unit (one proc in `cu.procedures`, its offset-0
/// body in `cu.ir_module.procedures`, the reconstructed interproc summary +
/// `redefined_procedures` + module `command_mutations` it depends on) and cache
/// the result keyed on the proc's offset-0 `FnLatticeKey`; the whole-module
/// [`finalise_optimisations`] then runs once over the rebased, assembled set.
/// Running it on the whole unit reproduces `optimise_unit` exactly.
#[must_use]
pub fn optimise_unit_raw(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> Vec<Optimisation> {
    let mut ctx = build_pass_context(cu, registry, dialect);
    run_passes(&mut ctx, cu, &PassId::all());

    // Determinism chokepoint.  Several passes iterate `HashMap`s
    // (`cu.procedures`, def-use chains, SSA blocks), so both the emission order
    // and the monotonic group ids vary run-to-run — and, critically, between the
    // offset-0 per-procedure memo build and the whole-module build.  Canonicalise
    // before overlap arbitration so the surviving set, its order, and group
    // numbering are byte-identical given an equal `CompilationUnit`.
    sort_optimisations(&mut ctx.optimisations);
    ctx.optimisations
}

/// `raw` without the `incr` rewrites that need a conversion beside them, where
/// the stored value itself folds to a constant.
fn without_steps_of_known_values(raw: &[Optimisation]) -> std::borrow::Cow<'_, [Optimisation]> {
    let folds = |step: &Optimisation| {
        raw.iter().any(|other| {
            other.code == DiagCode::O101
                && !other.hint_only
                && step.span.start() <= other.span.start()
                && other.span.end() <= step.span.end()
        })
    };
    let replaced = |step: &Optimisation| {
        step.code == DiagCode::O114 && !step.replacement.starts_with("incr ") && folds(step)
    };
    if !raw.iter().any(replaced) {
        return std::borrow::Cow::Borrowed(raw);
    }
    raw.iter().filter(|step| !replaced(step)).cloned().collect()
}

/// The second half of [`optimise_unit`]: the **whole-module tail** over a
/// canonicalised raw optimisation set — overlap selection, const-propagation/dead-store
/// coupling, the resurrected-reference guard, and group renumbering.  Reads
/// `cu.source` (absolute span slices) and iterates `cu.procedures` / `cu.methods`,
/// so it always runs over the **real whole-module unit** with the assembled,
/// rebased raw set — never a single-procedure unit.
#[must_use]
pub fn finalise_optimisations(
    raw: &[Optimisation],
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> Vec<Optimisation> {
    // Source folds can change the type and sharing of Tcl objects even
    // when their string contents are preserved. Keep the original source
    // when a representation observer is present and its producers are unknown.
    if cu
        .ir_module
        .facts
        .retained_source_bindings
        .as_ref()
        .is_some_and(|bindings| bindings.observes_value_representation(&cu.ir_module, registry))
    {
        return Vec::new();
    }
    let readable = if source_reads_as_utf8(cu, dialect) {
        std::borrow::Cow::Borrowed(raw)
    } else {
        without_introduced_characters(raw, &cu.source)
    };
    let readable = without_replaced_builtins(&readable, cu);
    let readable = without_steps_of_known_values(&readable);
    let mut selected = select_non_overlapping(&readable);
    // Couple constant propagation with dead-store removal: a `set x <const>`
    // whose every use was propagated away by a *surviving* O100/O101/O102/O103
    // rewrite is now dead and can be removed. Done after overlap selection so
    // the removal is emitted only when the propagations actually survived —
    // the group mechanism is not application-gating, so a survival check is
    // the safe coupling primitive.
    couple_propagated_const_dead_stores(cu, registry, dialect, &mut selected);
    // **Resurrected-reference guard (FP-OPT-08).** A def-elimination (an empty
    // replacement removing `set b 0`) is computed on the SSA, which may treat a
    // use as dead — e.g. `if {$b}` whose const-false condition makes the body
    // unreachable. But a *surviving* textual rewrite (unwrapping `if {$a}` to its
    // body) can keep that `$b` reference in the emitted output, so the def is not
    // actually dead. Drop any def-elimination whose target variable still appears
    // in another surviving optimisation's replacement text.
    drop_def_elims_resurrected_by_replacements(cu, registry, &mut selected);
    // Re-canonicalise: `couple_propagated_const_dead_stores` appends its O109
    // removals in `cu.procedures` / `cu.methods` HashMap-iteration order, which
    // differs run-to-run and — critically — between the offset-0 per-procedure
    // memo build and the whole-module build. Sort by the same total key as
    // above so the surviving set's order (and therefore `renumber_groups`'
    // group numbering, which walks this order) is byte-identical given an equal
    // `CompilationUnit`. Also keeps `output_is_sorted_by_span_start`.
    sort_optimisations(&mut selected);
    renumber_groups(&mut selected);
    // Bind only final worker results: raw/procedure memo output is not an
    // actionable whole-source group, and current analysis cannot donate this.
    // Public callers can supply arbitrary raw vectors; only actual raw worker
    // receipts can survive into an actionable final batch.
    for member in &mut selected {
        member.issued_rewrite = None;
    }
    selected
}

/// Whether every shell that runs the script reads it as the characters it
/// holds: under a declared script encoding, or under Tcl 9.
fn source_reads_as_utf8(
    cu: &CompilationUnit,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> bool {
    let declared = cu
        .ir_module
        .source_metadata_input
        .as_ref()
        .map_or_default(tcl_model::input::ResolvedAnalysisInput::script_encoding);
    matches!(
        declared,
        tcl_cmd_core::encoding::ScriptEncoding::Declared(_)
    ) || dialect
        .and_then(tcl_dialect::DialectProfile::runtime_version)
        .is_some_and(|version| version >= tcl_dialect::TclVersion::V9_0)
}

/// The rewrites whose text holds no character beyond ASCII that the source
/// does not hold itself, and with one that does, the rest of its group.
///
/// Tcl 8 reads a script in the system encoding, so `\xc0` written out as `À`
/// is another value where that encoding is not the file's. O124 writes only
/// comments, which are no value.
fn without_introduced_characters<'a>(
    raw: &'a [Optimisation],
    source: &str,
) -> std::borrow::Cow<'a, [Optimisation]> {
    let introduces = |member: &Optimisation| {
        member.code != DiagCode::O124
            && member
                .replacement
                .chars()
                .any(|c| !c.is_ascii() && !source.contains(c))
    };
    without_groups_of(raw, introduces)
}

/// The rewrites of code that still calls the builtins it names. A callback
/// such as `lsort -command` may have replaced one the module rebinds.
fn without_replaced_builtins<'a>(
    raw: &'a [Optimisation],
    cu: &CompilationUnit,
) -> std::borrow::Cow<'a, [Optimisation]> {
    let Some(bindings) = cu.ir_module.facts.retained_source_bindings.as_ref() else {
        return std::borrow::Cow::Borrowed(raw);
    };
    without_groups_of(raw, |member| {
        !member.hint_only
            && bindings.callback_may_replace_a_builtin_in(member.span, &cu.command_mutations)
    })
}

/// `raw` without the rewrites `refused` picks and the rest of their groups.
fn without_groups_of(
    raw: &[Optimisation],
    refused: impl Fn(&Optimisation) -> bool,
) -> std::borrow::Cow<'_, [Optimisation]> {
    let refused = raw.iter().map(refused).collect::<Vec<_>>();
    if !refused.contains(&true) {
        return std::borrow::Cow::Borrowed(raw);
    }
    let groups: std::collections::HashSet<u32> = raw
        .iter()
        .zip(&refused)
        .filter(|(_, refused)| **refused)
        .filter_map(|(member, _)| member.group)
        .collect();
    raw.iter()
        .zip(&refused)
        .filter(|(member, refused)| {
            !**refused && !member.group.is_some_and(|group| groups.contains(&group))
        })
        .map(|(member, _)| member.clone())
        .collect()
}

/// Run the ordinary raw worker once, retaining a complete collection receipt
/// only when the exact supplied unit came from the original source producer.
#[must_use]
pub fn optimise_unit_raw_report(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> super::OriginalRawOptimiserReport {
    let owner = cu.original_optimiser_prepared_unit(registry, dialect);
    let members = optimise_unit_raw(cu, registry, dialect);
    super::OriginalRawOptimiserReport::from_worker(members, owner)
}

/// Finalise one complete original raw collection. Arbitrary vectors remain
/// report-only through `finalise_optimisations`; no current unit donates issuance.
#[must_use]
pub fn finalise_original_optimiser_report(
    raw: &super::OriginalRawOptimiserReport,
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> Vec<Optimisation> {
    let owner = raw
        .current_owner(cu, registry, dialect)
        .filter(|owner| owner.is_whole_source_unit())
        .cloned();
    let mut selected = finalise_optimisations(raw.members(), cu, registry, dialect);
    if let Some(owner) = owner {
        super::original_report::issue_final(&mut selected, &owner, cu, registry, dialect);
    }
    selected
}

/// Exact original definition operands for the command removed by this edit.
/// This is a protective source-rewrite query: names can withdraw a deletion,
/// never establish runtime cells or authorise executing the replacement.
/// Unavailable original geometry/selection stays unavailable.
fn elim_target_vars(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    deletion: tcl_lexer::Span,
    dead_structure: bool,
) -> Option<Vec<String>> {
    let module = &cu.ir_module;
    if module.source.try_text().ok()? != cu.source
        || module.registry_snapshot.as_ref()?.semantic_key() != registry.snapshot().semantic_key()
    {
        return None;
    }
    // A dead structure's removal (O112: a constant-false `if`, `while` or
    // `for`) deletes a body the structure never enters, and an unreachable
    // statement's (O107) never runs. A statement the solver proves never runs
    // defines nothing, so only reachable statements name the definitions such
    // a removal withdraws.
    let first = cu
        .all_body_function_units()
        .flat_map(|unit| {
            unit.cfg
                .blocks
                .iter()
                .filter(move |(block, _)| {
                    !dead_structure
                        || unit.complexity_guarded
                        || unit.sccp.executable_blocks.contains(block)
                })
                .flat_map(move |(&block, data)| {
                    data.statements
                        .iter()
                        .enumerate()
                        .filter_map(move |(index, _)| {
                            let span =
                                unit.abs_span(unit.cfg.statement_source_edit_span(block, index)?);
                            (deletion.start() <= span.start() && span.end() <= deletion.end())
                                .then_some((span, unit, block, index))
                        })
                })
        })
        .min_by_key(|(span, _, _, _)| (span.start(), std::cmp::Reverse(span.len())));
    let Some((_, unit, block, index)) = first else {
        // A non-statement deletion (for example a whole declaration) is not a
        // variable definition. Definition-removal codes need their own carrier.
        return Some(Vec::new());
    };
    let tokens = unit.cfg.source_tokens_at(block, index)?;
    let binding = tokens.source_binding()?;
    let origin = binding.source_origin()?;
    if !matches!(
        origin.kind(),
        tcl_names::origin::SourceOriginKind::Authored(_)
    ) || origin.source_image() != &module.source
        || binding
            .original_lexer_config_for_tokens(tokens)?
            .normalized()
            != module.lexer_config.normalized()
    {
        return None;
    }
    let normal =
        tcl_binding::registry_invocation::normal_transfer_invocation_with_metadata_context(
            registry,
            Some(unit.invocation_metadata_context(registry)?),
            tokens,
        )?;
    normal_definition_reference_names(&normal, &binding.variable_context, registry)
}

/// Combine original operand names and already-bound canonical projections.
/// The common operand/cell owners select CString/counting, array decomposition
/// and aliases; this consumer never parses a reporting command head or argv.
fn normal_definition_reference_names(
    normal: &tcl_binding::registry_invocation::NormalTransferInvocation,
    context: &tcl_binding::var_resolve::ResolveContext,
    registry: FactView<'_>,
) -> Option<Vec<String>> {
    let outputs = normal.variable_output_arguments()?;
    let mut names = normal.definition_names();
    // Unknown variable operands cannot turn an absence of printable names
    // into a licence to delete their original definition.
    for index in outputs {
        normal.argument_literal(index)?;
    }
    for place in normal.definition_places(context, registry) {
        let canonical = tcl_binding::var_resolve::canonical_binding_value_name(&place)?;
        names.push(canonical);
        names.push(place.name);
    }
    let mut roots = Vec::new();
    for name in names {
        // These are selected values, not substitution syntax. In particular
        // a literal `$name` must keep its leading dollar byte.
        roots.push(
            tcl_syntax::naming::split_element_ref(&name)
                .map_or(name.clone(), |(base, _)| base.to_owned()),
        );
    }
    roots.sort_unstable();
    roots.dedup();
    Some(roots)
}

/// Drop a def-elimination (empty replacement) when its target variable still
/// appears as `$var` / `${var}` in another *surviving* optimisation's
/// replacement — the SSA judged the def dead, but a surviving textual rewrite
/// resurrected a reference to it (FP-OPT-08).
///
/// A **group-mate** never resurrects. One group is a single atomic rewrite, so
/// a code-sinking (O125) insertion carrying the sunk `set x …` *and* the `$x`
/// that consumes it is the very reason its paired deletion exists; reading it
/// as a resurrection would keep the assignment in both places. Group-mates are
/// therefore skipped when scanning for a resurrecting reference, and a
/// deletion that *is* dropped takes the rest of its group with it — the group
/// is applied all-or-nothing, never partially, exactly as
/// [`select_non_overlapping`] guarantees earlier in this tail.
fn drop_def_elims_resurrected_by_replacements(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    selected: &mut Vec<Optimisation>,
) {
    // naming.optimiser.original-definition-resurrection-guard
    // docs/design/analysis/name-resolution-proofs/optimiser-original-definition-resurrection-guard.md
    let elims: Vec<(usize, Option<Vec<String>>)> = selected
        .iter()
        .enumerate()
        .filter(|(_, o)| o.replacement.trim().is_empty())
        .map(|(i, o)| {
            let names = elim_target_vars(
                cu,
                registry,
                o.span,
                matches!(o.code, DiagCode::O107 | DiagCode::O112),
            )
            .and_then(|names| {
                (!names.is_empty()
                    || !matches!(o.code, DiagCode::O109 | DiagCode::O125 | DiagCode::O126))
                .then_some(names)
            });
            (i, names)
        })
        .collect();
    if elims.is_empty() {
        return;
    }
    let mut drop: Vec<usize> = elims
        .iter()
        .filter(|(i, names)| {
            let Some(names) = names else {
                return true;
            };
            let group = selected[*i].group;
            selected.iter().enumerate().any(|(j, o)| {
                j != *i
                    && !(group.is_some() && o.group == group)
                    && names
                        .iter()
                        .any(|name| count_var_refs(&o.replacement, name) > 0)
            })
        })
        .map(|(i, _)| *i)
        .collect();
    let dropped_groups: std::collections::HashSet<u32> =
        drop.iter().filter_map(|i| selected[*i].group).collect();
    if !dropped_groups.is_empty() {
        drop.extend(
            selected
                .iter()
                .enumerate()
                .filter(|(_, o)| o.group.is_some_and(|g| dropped_groups.contains(&g)))
                .map(|(i, _)| i),
        );
    }
    drop.sort_unstable();
    drop.dedup();
    for idx in drop.into_iter().rev() {
        selected.remove(idx);
    }
}

/// Whether `code` consumes the `$var` reads it removes: a *direct*
/// constant-propagation rewrite — a `$var` substituted by its value (O100) or
/// forwarded from its reaching def (O102) — or the deletion of a dead store
/// (O109), whose reads go with its line.
///
/// Deliberately excludes the expr / proc *folds* (O101 / O103): those consume
/// a `$var` inside a `[expr …]` / `[proc …]` that collapses to a literal,
/// which makes the feeding def merely *unused* rather than *propagated*. At
/// the top level the optimiser keeps such a def (the conservative O126 "maybe a
/// global" case — `set a 3; puts [expr {$a + 1}]` keeps `set a 3`), and inside
/// a proc the ordinary dead-store pass removes it. Counting the fold here
/// would wrongly couple-remove the top-level def.
fn is_propagation_code(code: DiagCode) -> bool {
    matches!(code, DiagCode::O100 | DiagCode::O102 | DiagCode::O109)
}

/// How many `$var` / `${var}` references `opt` consumed — present in its
/// original source span but gone from its replacement. Counted (not just
/// detected) so one string rewrite that folds several `$var` occurrences is
/// tallied correctly.
fn consumed_var_count(opt: &Optimisation, source: &str, var: &str) -> usize {
    let (s, e) = (opt.span.start() as usize, opt.span.end() as usize);
    if s >= e || e > source.len() {
        return 0;
    }
    let before = count_var_refs(&source[s..e], var);
    let after = count_var_refs(&opt.replacement, var);
    before.saturating_sub(after)
}

/// Couple constant propagation with dead-store removal — see the call site in
/// [`optimise_unit`]. For each single-def constant scalar variable whose every
/// use was propagated by a surviving rewrite, append an `O109` removal of the
/// defining `set`. Conservative on every axis: a single safe-to-delete
/// constant def, all uses simple `Operand` reads each covered by a surviving
/// propagation that consumed the `$var`, no aliasing / RMW-hidden / global /
/// array involvement, the textual `$var` count equal to the use count (no
/// untracked reference), and the removal span free of overlap with any selected
/// rewrite. iRules dialects are skipped (cross-event variable lifetimes need
/// the connection-scope model, out of scope here).
fn couple_propagated_const_dead_stores(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    selected: &mut Vec<Optimisation>,
) {
    if tcl_unit::taint::is_irules_dialect(dialect) {
        return;
    }
    // Whole-module variable-trace facts: a dynamic trace
    // target makes every name potentially traced, so no propagated const
    // def is provably dead anywhere in the module.
    if cu.ir_module.has_dynamic_variable_trace {
        return;
    }
    let source = &cu.source;
    let mut functions: Vec<&tcl_unit::api::FunctionUnit> = vec![&cu.top_level];
    functions.extend(cu.procedures.values());
    functions.extend(cu.methods.values());

    // A removal deletes the reads on its line, so one round's removals can
    // leave an earlier constant store with no reference left: iterate.
    while couple_propagated_const_dead_stores_once(cu, registry, source, &functions, selected) {}
}

/// One round of [`couple_propagated_const_dead_stores`]; true when it added
/// a removal.
fn couple_propagated_const_dead_stores_once(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    source: &str,
    functions: &[&tcl_unit::api::FunctionUnit],
    selected: &mut Vec<Optimisation>,
) -> bool {
    let mut removals: Vec<Optimisation> = Vec::new();
    let policy = tcl_values::expr::FoldPolicy::from_registry(registry)
        .with_precision_unwritten(!cu.command_mutations.may_set_precision());
    for &fu in functions {
        // Skip a function the complexity guard excluded from deep analysis:
        // its lattices are trivial, so const/dead-store coupling has nothing
        // sound to act on.
        if fu.complexity_guarded || fu.cfg.has_opaque_native_accesses() {
            continue;
        }
        couple_const_dead_stores_in_function(
            fu,
            &cu.ir_module,
            registry,
            source,
            selected,
            policy,
            &mut removals,
        );
    }

    // Append each removal, reconciling it against the already-selected
    // rewrites. The def line is disjoint from the use propagations (those land
    // at the use sites on other lines), but a rewrite *inside* the def line —
    // the O101 expr-fold of `set x [expr {1+1}]`, or an O100/O102 inside the
    // RHS — is fully contained in the line being deleted, so the deletion
    // supersedes it: drop those and emit the removal. A rewrite that only
    // *partially* overlaps the line (a structural O112 spanning past it) is
    // left intact and the removal skipped.
    let mut added = false;
    for rem in removals {
        if selected
            .iter()
            .any(|o| o.code == rem.code && o.span == rem.span && o.replacement == rem.replacement)
        {
            continue;
        }
        let contains =
            |o: &Optimisation| rem.span.start() <= o.span.start() && o.span.end() <= rem.span.end();
        let partial_overlap = selected.iter().any(|o| {
            !o.hint_only
                && rem.span.start() < o.span.end()
                && o.span.start() < rem.span.end()
                && !contains(o)
        });
        if partial_overlap {
            continue;
        }
        selected.retain(|o| o.hint_only || !contains(o));
        selected.push(rem);
        added = true;
    }
    added
}

/// Per-function read-only state for the const-dead-store coupling check,
/// borrowed across each def-use chain.
struct CoupleCtx<'a> {
    fu: &'a tcl_unit::api::FunctionUnit,
    module: &'a tcl_binding::command_binding::ir::Module,
    registry: FactView<'a>,
    source: &'a str,
    selected: &'a [Optimisation],
    def_count: std::collections::HashMap<&'a str, usize>,
    scope_aliases: std::collections::HashSet<String>,
    rmw_hidden: std::collections::HashSet<String>,
    /// Absolute spans of the selected dead-store deletions.
    deleted: Vec<tcl_lexer::Span>,
    /// [`tcl_binding::command_binding::ir::Module::traced_variables`] — canonical (`::`-stripped)
    /// names under an active variable trace anywhere in the module.
    traced: &'a std::collections::BTreeSet<String>,
    policy: tcl_values::expr::FoldPolicy,
}

fn couple_const_dead_stores_in_function(
    fu: &tcl_unit::api::FunctionUnit,
    module: &tcl_binding::command_binding::ir::Module,
    registry: FactView<'_>,
    source: &str,
    selected: &[Optimisation],
    policy: tcl_values::expr::FoldPolicy,
    removals: &mut Vec<Optimisation>,
) {
    use tcl_lowering::def_use::DefKind;

    let Some(metadata) = fu.invocation_metadata_context_for_module(registry, module) else {
        return;
    };
    // Per-variable def count — only single-def scalars qualify.
    let mut def_count: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for chain in fu.def_use.chains.values() {
        if chain.definition.kind == DefKind::Statement
            && let Some(symbol) = fu.def_use.symbol(&fu.ssa, chain.key.0)
        {
            *def_count.entry(fu.ssa.var_name(symbol)).or_insert(0) += 1;
        }
    }

    // Statements a selected dead-store deletion removes read nothing.
    let deleted: Vec<tcl_lexer::Span> = selected
        .iter()
        .filter(|o| !o.hint_only && o.code == DiagCode::O109 && o.replacement.is_empty())
        .map(|o| o.span)
        .collect();
    let ctx = CoupleCtx {
        fu,
        module,
        registry,
        source,
        selected,
        def_count,
        scope_aliases: tcl_analysis::scope_aliases::scan_scope_aliases_with_metadata_context(
            &fu.cfg,
            registry,
            Some(metadata),
        ),
        rmw_hidden: tcl_unit::source_reads::collect_rmw_hidden_reads_outside(
            fu, registry, &deleted,
        ),
        deleted,
        traced: &module.traced_variables,
        policy,
    };

    for chain in fu.def_use.chains.values() {
        if let Some(removal) = couple_const_dead_store_chain(&ctx, chain) {
            removals.push(removal);
        }
    }
}

/// Decide whether one def-use `chain` is a const dead store fully consumed by
/// propagation, returning the O109 removal to emit when so. Extracted from
/// [`couple_const_dead_stores_in_function`].
/// The runtime consumes the store even when every script read was
/// propagated (`tcl_precision` on 8.x formats later doubles).
fn store_is_externally_read(
    fu: &tcl_unit::api::FunctionUnit,
    chain: &tcl_lowering::def_use::DefUseChain,
    symbol: tcl_lowering::ssa::Symbol,
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    fu.ssa.cell_key(symbol).is_some_and(|cell| {
        fu.writes_externally_read_special_variable(
            &chain.definition,
            cell,
            registry,
            registry
                .profile()
                .map(tcl_dialect::DialectProfile::surface_query),
        )
    })
}

fn couple_const_dead_store_chain(
    ctx: &CoupleCtx<'_>,
    chain: &tcl_lowering::def_use::DefUseChain,
) -> Option<Optimisation> {
    use tcl_lowering::def_use::{DefKind, UseKind};
    use tcl_values::lattice::LatticeValue;

    let CoupleCtx {
        fu,
        module,
        registry,
        source,
        selected,
        def_count,
        scope_aliases,
        rmw_hidden,
        deleted,
        traced,
        policy,
    } = ctx;

    if chain.definition.kind != DefKind::Statement {
        return None;
    }
    let symbol = fu.def_use.symbol(&fu.ssa, chain.key.0)?;
    let var = fu.ssa.var_name(symbol);
    if store_is_externally_read(fu, chain, symbol, *registry) {
        return None;
    }
    // Single constant scalar def, never aliased / global / RMW-hidden /
    // traced. The whole-module trace fact stores the canonical
    // (`::`-stripped) spelling, so an unqualified store still
    // matches a `trace add variable ::var …` installed anywhere.
    if def_count.get(var).copied().unwrap_or(0) != 1 {
        return None;
    }
    if tcl_syntax::naming::is_absolute(var)
        || super::elimination::store_is_seen_elsewhere(fu, chain, scope_aliases)
        || rmw_hidden.contains(var)
        || tcl_binding::command_binding::trace_registrations::name_may_be_observed(
            *traced,
            var,
            false,
            tcl_binding::command_binding::trace_registrations::ObservationPolicy::Module,
        )
    {
        return None;
    }
    // The chain retains cell identity; display names are only used by the
    // textual coupling guards above and below.
    let is_const = fu
        .sccp
        .values
        .get(&(symbol, chain.key.1))
        .is_some_and(|lv| matches!(lv, LatticeValue::Const(_)));
    if !is_const {
        return None;
    }
    // Any def-tracked use must be a simple operand read — a phi/terminator
    // use means the value flows somewhere a textual `$var` scan can't see,
    // so bail conservatively.
    if chain
        .uses
        .iter()
        .filter(|u| !use_is_deleted(fu, u, deleted))
        .any(|u| !matches!(u.kind, UseKind::Operand))
    {
        return None;
    }
    let def_block_id = fu.cfg.block_id(&chain.definition.block)?;
    let def_block = fu.cfg.blocks.get(&def_block_id)?;
    let def_idx = usize::try_from(chain.definition.statement_index).ok()?;
    fu.cfg
        .statement_source_edit_span(fu.cfg.block_id(&chain.definition.block)?, def_idx)?;
    let def_stmt = def_block.statements.get(def_idx)?;
    // A statement the solver proved raises keeps its raise, and a definition
    // a raise preserved holds the value before it, not one the statement
    // computed: neither is a constant store to remove.
    let preserved = fu.sccp.preserved.contains_key(&(symbol, chain.key.1));
    if preserved || fu.sccp.raised.contains(&(def_block_id, def_idx)) {
        return None;
    }
    // The def must be a const-foldable scalar assignment whose inlined
    // value carries no substitution metacharacters. Two shapes qualify:
    //
    //   * `set x <literal>` (`AssignConst`) inlines its literal verbatim.
    //   * `set x [expr {1+1}]` (`AssignExpr` / `AssignValue`) was proven
    //     `Const` by SCCP above, so O100 substituted the *rendered
    //     constant* (`2`), not the original expression text. These are
    //     removed too once the fold and propagation are applied.
    //
    // Either way reject a value bearing `$ [ ] \`: it could re-substitute
    // differently once inlined, so those are left to the conservative path.
    let inlined_value = coupled_constant_value(fu, def_stmt, (symbol, chain.key.1), *policy)?;
    if inlined_value.contains(['$', '[', ']', '\\']) {
        return None;
    }
    // Pure constant assignment — removing it loses no observable effect.
    let purity = super::elimination::PurityCtx {
        registry: Some(*registry),
        interproc_pure:
            &std::collections::HashSet::<tcl_binding::command_binding::ir::ProcedureId>::new(),
        config: fu.source_lexer_config(),
        metadata: fu.invocation_metadata_context_for_module(*registry, module),
        module: Some(module),
    };
    let block = fu.cfg.block_id(&chain.definition.block)?;
    let index = usize::try_from(chain.definition.statement_index).ok()?;
    if !super::elimination::assignment_safe_to_delete_at(fu, block, index, purity) {
        return None;
    }

    if !every_reference_propagated(fu, source, selected, var) {
        return None;
    }

    // Approach B: `def_stmt` is from `fu.cfg` (relative to `base_offset`).
    // Widen past the inner-end convention before deleting: a value word that
    // is quoted, braced, or bracketed leaves its closer outside the statement
    // Widen past the inner-end convention before taking the line: a quoted
    // value word leaves its closer outside the statement span, and a deletion
    // that stops short of it strands the closer on a line of its own.
    let written = original_statement_rewrite_span_in(
        source,
        module,
        *registry,
        module.lexer_config,
        fu.abs_span(def_stmt.source_edit_span()?),
    )?;
    let del_span = line_delete_span(source, written);
    Some(Optimisation::new(
        DiagCode::O109,
        "Eliminate dead store",
        del_span,
        "",
    ))
}

fn use_is_deleted(
    fu: &tcl_unit::api::FunctionUnit,
    site: &tcl_lowering::def_use::UseSite,
    deleted: &[tcl_lexer::Span],
) -> bool {
    let Ok(index) = usize::try_from(site.statement_index) else {
        return false;
    };
    let Some(statement) = fu
        .cfg
        .block_id(&site.block)
        .and_then(|block| fu.cfg.blocks.get(&block))
        .and_then(|block| block.statements.get(index))
    else {
        return false;
    };
    let span = fu.abs_span(statement.span());
    deleted
        .iter()
        .any(|d| d.start() <= span.start() && span.end() <= d.end())
}

fn coupled_constant_value(
    function: &tcl_unit::api::FunctionUnit,
    statement: &tcl_binding::command_binding::ir::Statement,
    value: (tcl_lowering::ssa::Symbol, u32),
    policy: tcl_values::expr::FoldPolicy,
) -> Option<String> {
    Some(match statement {
        tcl_binding::command_binding::ir::Statement::AssignConst { value, .. } => value.clone(),
        tcl_binding::command_binding::ir::Statement::AssignExpr { .. }
        | tcl_binding::command_binding::ir::Statement::AssignValue { .. } => {
            let Some(tcl_values::lattice::LatticeValue::Const(c)) =
                function.sccp.values.get(&value)
            else {
                return None;
            };
            super::helpers::literals::format_constant_with_policy(c, policy)?
        }
        _ => return None,
    })
}

/// Textual coupling check (robust to def-use gaps such as
/// string-interpolation reads): count `$var` references across the
/// function, then count how many a *surviving* propagation actually
/// consumed. The def is removable only when at least one reference existed
/// and **every** reference was propagated away. A braced literal `{$var}`
/// (no substitution) or an array `$var(i)` read is counted but never
/// consumed, so the counts diverge and the def is kept — conservative and
/// safe. Extracted from [`couple_const_dead_store_chain`].
fn every_reference_propagated(
    fu: &tcl_unit::api::FunctionUnit,
    source: &str,
    selected: &[Optimisation],
    var: &str,
) -> bool {
    let (fs, fe) = function_source_span(fu);
    if fs >= fe || fe > source.len() {
        return false;
    }
    let func_src = &source[fs..fe];
    let total_refs = count_var_refs(func_src, var);
    if total_refs == 0 {
        // Never read (or read only in a non-substituting form) — the
        // existing unused-variable pass owns this; not a propagation
        // coupling.
        return false;
    }
    // Miscompilation guard: the variable name must appear as a *bareword*
    // exactly once — the def target. Any other bareword occurrence is a
    // by-name read the `$var` scan can't see (`[set x]`, `info exists x`,
    // `upvar … x`, a `"…x…"` literal, …); removing the def would then drop a
    // value still consumed. Conservative: a stray textual `x` keeps the def.
    if bareword_occurrences(func_src, var) != 1 {
        return false;
    }
    // Attribute a propagation to this function by its *start* offset —
    // a rewrite never spans two functions, and a word-token's span may
    // run one past `fe` (the inner-end convention leaves the closing
    // delimiter outside the statement span).
    let counted = |o: &&Optimisation| {
        !o.hint_only
            && is_propagation_code(o.code)
            && (o.span.start() as usize) >= fs
            && (o.span.start() as usize) <= fe
    };
    // A rewrite inside a counted deletion is consumed once, by the deletion.
    let within_deletion = |o: &Optimisation| {
        selected.iter().filter(counted).any(|d| {
            d.code == DiagCode::O109
                && !std::ptr::eq(d, o)
                && d.span.start() <= o.span.start()
                && o.span.end() <= d.span.end()
        })
    };
    let consumed: usize = selected
        .iter()
        .filter(counted)
        .filter(|o| !within_deletion(o))
        .map(|o| consumed_var_count(o, source, var))
        .sum();
    consumed == total_refs
}

/// Source byte range spanning every statement of `fu` (for textual reference
/// counting). Falls back to an empty range when the function has no spans.
fn function_source_span(fu: &tcl_unit::api::FunctionUnit) -> (usize, usize) {
    let mut lo = u32::MAX;
    let mut hi = 0u32;
    for block in fu.cfg.blocks.values() {
        for stmt in &block.statements {
            let sp = stmt.span();
            if sp.start() < lo {
                lo = sp.start();
            }
            if sp.end() > hi {
                hi = sp.end();
            }
        }
        if let Some(t) = block
            .terminator
            .as_ref()
            .and_then(tcl_binding::command_binding::cfg::Terminator::span)
        {
            if t.start() < lo {
                lo = t.start();
            }
            if t.end() > hi {
                hi = t.end();
            }
        }
    }
    if lo == u32::MAX {
        (0, 0)
    } else {
        // Approach B: `fu`'s CFG spans are relative to its `base_offset`; return
        // absolute positions so the `source[fs..fe]` slice and the comparison
        // against (absolute) emitted optimisation spans are correct on the
        // memoised offset-0 path.
        (fu.abs_pos(lo) as usize, fu.abs_pos(hi) as usize)
    }
}

/// Canonicalise group ids in-place to `0, 1, 2, …` by order of first appearance.
///
/// Group ids are allocated by a monotonic counter during pass execution, so
/// their absolute values depend on the (`HashMap`-iteration) order in which
/// grouped rewrites were emitted.  Only the *partition* they encode is
/// semantically meaningful (members of one group apply all-or-nothing), so
/// remapping each distinct id to a first-appearance index makes the values
/// deterministic while preserving the partition.  `opts` is assumed already in
/// canonical order.
fn renumber_groups(opts: &mut [Optimisation]) {
    use std::collections::HashMap;
    let mut remap: HashMap<u32, u32> = HashMap::new();
    let mut next = 0u32;
    for o in opts.iter_mut() {
        if let Some(g) = o.group {
            let new = *remap.entry(g).or_insert_with(|| {
                let v = next;
                next += 1;
                v
            });
            o.group = Some(new);
        }
    }
}

/// Run every pass over `cu` and return the **O109 dead stores** the
/// elimination pass determined eliminable (each keyed by function / block /
/// statement / SSA value). Mirrors [`optimise_unit`] but exposes the
/// structured dead-store records ([`PassContext::dead_stores`]) instead of
/// the optimisation list — so tools (the compiler explorer's `cfgPostSsa`
/// analysis, dead-store callouts, and `stats`) can show dead stores from
/// where Rust actually computes them, with the optimiser's full suppression
/// applied (purity, scope aliases, place model, cross-event scope).
#[must_use]
pub fn find_dead_stores(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> Vec<DeadStore> {
    let mut ctx = build_pass_context(cu, registry, dialect);
    run_passes(&mut ctx, cu, &PassId::all());
    ctx.dead_stores
}

/// Run the passes one at a time over a shared context and return, for each
/// [`PassId`] in [`PassId::all`] order, the optimisations *that pass*
/// produced (raw, before overlap arbitration). Powers the explorer's
/// "optimiser pass pipeline" view onto this pass sequence.
///
/// Equivalent to [`optimise_unit`] in effect (each pass sees the prior
/// passes' context), but it attributes every finding to its originating pass.
#[must_use]
pub fn optimise_by_pass(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> Vec<(PassId, Vec<Optimisation>)> {
    let mut ctx = build_pass_context(cu, registry, dialect);
    let mut by_pass = Vec::new();
    for pass in PassId::all() {
        let before = ctx.optimisations.len();
        run_passes(&mut ctx, cu, &[pass]);
        by_pass.push((pass, ctx.optimisations[before..].to_vec()));
    }
    by_pass
}

/// Compatibility entry point for test and external dialect-name callers.
///
/// Typed callers should use [`optimise_raw_for_profile`].
#[must_use]
pub fn optimise_raw(
    source: &str,
    registry: FactView<'_>,
    dialect: Option<&str>,
) -> Vec<Optimisation> {
    // A registry projected for a profile (a pack overlay's, say) carries that
    // profile: a caller naming no dialect over it analyses the document that
    // profile's interpreter runs. A profile-less registry stays dialect-blind.
    optimise_raw_for_profile(
        source,
        registry,
        dialect
            .map(|name| tcl_registry::model::ingress::resolve_environment(name).analyser_profile())
            .or_else(|| registry.profile()),
    )
}

/// Build, run every pass, and return the full *unfiltered* optimisation list
/// (no overlap resolution) under an already-resolved profile. Exposed mainly
/// for tests that inspect raw per-pass output before manager arbitration.
#[must_use]
pub fn optimise_raw_for_profile(
    source: &str,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> Vec<Optimisation> {
    // Split the raw CU build to avoid `with_interprocedural`'s taint
    // re-run (irrelevant for `optimise_raw`'s test callers) — but `cu.interproc`
    // is still populated (`try_fold_static_proc_call` / `try_o103_proc_fold`
    // in `propagation` read it directly, the same field `optimise_unit_raw`'s
    // production callers populate via `with_interprocedural`), so an O103
    // interprocedural fold behaves identically whether exercised through this
    // helper or the real pipeline.
    let mut cu = dialect.map_or_else(
        || CompilationUnit::build_for(source, registry, false),
        |profile| CompilationUnit::build_for_profile(source, registry, false, profile),
    );
    if !cu.prepare_raw_optimiser_interprocedural(registry, dialect) {
        return Vec::new();
    }
    let mut ctx = build_pass_context(&cu, registry, dialect);
    run_passes(&mut ctx, &cu, &PassId::all());
    ctx.optimisations
}

/// Apply the non-hint-only optimisation rewrites to `source`, returning the
/// rewritten text.  Edits are applied in reverse-offset order (so earlier
/// offsets stay valid) and deduplicated by `(offset, length)`.  Spans are
/// half-open `[start, end)`, so the byte range is `span.start()..span.end()`.
#[must_use]
pub fn apply_optimisations(source: &str, optimisations: &[Optimisation]) -> String {
    apply_optimisations_reporting(source, optimisations).0
}

/// Apply edits and report only the candidates that actually changed text.
fn apply_optimisations_reporting(
    source: &str,
    optimisations: &[Optimisation],
) -> (String, Vec<Optimisation>) {
    let mut edits: Vec<&Optimisation> = optimisations
        .iter()
        .filter(|optimisation| !optimisation.hint_only)
        .filter(|optimisation| {
            source
                .get(optimisation.span.as_range())
                .is_some_and(|text| text != optimisation.replacement)
        })
        .collect();
    edits.sort_by_key(|optimisation| std::cmp::Reverse(optimisation.span.start()));
    let mut seen = std::collections::HashSet::new();
    let mut result = source.to_owned();
    let mut applied = Vec::with_capacity(edits.len());
    for optimisation in edits {
        let range = optimisation.span.as_range();
        if !seen.insert(optimisation.span) {
            continue;
        }
        if result.get(range.clone()).is_some() {
            result.replace_range(range, &optimisation.replacement);
            applied.push(optimisation.clone());
        }
    }
    (result, applied)
}

/// Iteratively optimise `source` until a fixpoint or `max_iterations` is
/// reached, skipping any optimisation whose code is in `disabled` (upper-cased
/// code strings) on **every** pass.
///
/// Returns `(final_source, applied_optimisations, iterations_used)` — the
/// iteration count is one per pass attempted, including the final pass that
/// finds nothing new. A single-pass profile is simply `max_iterations == 1`.
///
/// `tcl pkg discover` uses it; `tcl opt` runs `optimise_under_policy` instead.
#[must_use]
pub fn optimise_source_multipass_filtered<S: std::hash::BuildHasher>(
    source: &str,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    max_iterations: usize,
    disabled: &std::collections::HashSet<String, S>,
) -> (String, Vec<Optimisation>, usize) {
    optimise_source_multipass_admitting(source, registry, dialect, max_iterations, |_, kept| {
        kept.into_iter()
            .filter(|o| !disabled.contains(o.code.as_str()))
            .collect()
    })
}

/// The general form behind [`optimise_source_multipass_filtered`]: `admit`
/// decides, once per pass, which of that pass's candidates are applied.
///
/// It is handed the text the pass actually ran over, not the original source,
/// because a *line-keyed* rule cannot be resolved once up front. Suppression
/// directives (`# noqa`, `# tcl-lsp: disable=`) name a line, and every applied
/// rewrite shifts the lines below it — so a policy resolved against the
/// original numbering would, from the second pass on, silence the wrong
/// rewrites. Re-resolving per pass is what keeps a directive attached to the
/// statement its author wrote it above.
///
/// A code-keyed rule has no such problem, which is why the `disabled`-set
/// wrapper can ignore the text argument entirely.
#[must_use]
pub fn optimise_source_multipass_admitting<F>(
    source: &str,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    max_iterations: usize,
    admit: F,
) -> (String, Vec<Optimisation>, usize)
where
    F: FnMut(&str, Vec<Optimisation>) -> Vec<Optimisation>,
{
    optimise_source_multipass_using(
        source,
        max_iterations,
        |current| optimise_with_dialect(current, registry, dialect),
        admit,
    )
}

/// Rebuild each pass with the complete supplied editing input. Each source
/// image receives a new source-only entry; no Native entry crosses a rewrite.
/// Missing or foreign ownership returns the original text without candidates.
#[must_use]
pub fn optimise_source_multipass_admitting_with_analysis_input<F>(
    source: &str,
    registry: FactView<'_>,
    input: Option<&tcl_model::input::ResolvedAnalysisInput>,
    max_iterations: usize,
    admit: F,
) -> (String, Vec<Optimisation>, usize)
where
    F: FnMut(&str, Vec<Optimisation>) -> Vec<Optimisation>,
{
    optimise_source_multipass_admitting_at(source, None, (registry, input), max_iterations, admit)
}

/// [`optimise_source_multipass_admitting_with_analysis_input`] for the file
/// at `file_path`, whose stub sidecar declares commands as the diagnostics
/// read them (#2366).
#[must_use]
pub fn optimise_source_multipass_admitting_at<F>(
    source: &str,
    file_path: Option<&str>,
    (registry, input): (
        FactView<'_>,
        Option<&tcl_model::input::ResolvedAnalysisInput>,
    ),
    max_iterations: usize,
    admit: F,
) -> (String, Vec<Optimisation>, usize)
where
    F: FnMut(&str, Vec<Optimisation>) -> Vec<Optimisation>,
{
    optimise_source_multipass_with_input(
        source,
        (registry, input, file_path),
        max_iterations,
        OptimisationSourcePurpose::Supplied,
        admit,
    )
}

/// Multipass optimisation for an explicitly Standalone authoring request, with
/// the actual complete source metadata/configuration retained on every new image.
/// The supplied-document facade remains separate and cannot reopen this purpose.
#[must_use]
pub fn optimise_source_multipass_admitting_standalone_with_analysis_input<F>(
    source: &str,
    registry: FactView<'_>,
    input: Option<&tcl_model::input::ResolvedAnalysisInput>,
    max_iterations: usize,
    admit: F,
) -> (String, Vec<Optimisation>, usize)
where
    F: FnMut(&str, Vec<Optimisation>) -> Vec<Optimisation>,
{
    optimise_source_multipass_with_input(
        source,
        (registry, input, None),
        max_iterations,
        OptimisationSourcePurpose::Standalone,
        admit,
    )
}

#[derive(Clone, Copy)]
enum OptimisationSourcePurpose {
    Supplied,
    Standalone,
}

fn optimise_source_multipass_with_input<F>(
    source: &str,
    (registry, input, file_path): (
        FactView<'_>,
        Option<&tcl_model::input::ResolvedAnalysisInput>,
        Option<&str>,
    ),
    max_iterations: usize,
    purpose: OptimisationSourcePurpose,
    admit: F,
) -> (String, Vec<Optimisation>, usize)
where
    F: FnMut(&str, Vec<Optimisation>) -> Vec<Optimisation>,
{
    let Some(input) = input.filter(|input| {
        tcl_binding::registry_invocation::InvocationMetadataContext::for_source_input(
            registry,
            input,
            input.lexer_config(),
            Some(input.unit_profile()),
        )
        .is_some()
    }) else {
        return (source.to_owned(), Vec::new(), 0);
    };
    optimise_source_multipass_using(
        source,
        max_iterations,
        |current| {
            let declared = tcl_binding::stubs::document_declared_surface(
                current,
                file_path,
                input.analyser_profile().name,
            );
            let options = tcl_unit::api::UnitBuildOptions {
                registry,
                defer_top_level: false,
                config: input.lexer_config(),
                dialect: Some(input.unit_profile()),
                external_call_sites: None,
                declared_commands: Some(&declared),
            };
            let unit = match purpose {
                OptimisationSourcePurpose::Standalone => {
                    let Some(unit) = CompilationUnit::build_standalone_with_analysis_input(
                        current, options, input,
                    ) else {
                        return Vec::new();
                    };
                    unit
                }
                OptimisationSourcePurpose::Supplied => {
                    let entry =
                        tcl_binding::command_binding::SourceAnalysisEntry::for_supplied_source(
                            registry,
                            input,
                            input.lexer_config(),
                            Some(input.unit_profile()),
                        );
                    CompilationUnit::build_with_analysis_input(
                        current,
                        options,
                        Some(&entry),
                        input,
                    )
                }
            }
            .with_interprocedural(registry, Some(input.unit_profile()));
            optimise_unit(&unit, registry, Some(input.unit_profile()))
        },
        admit,
    )
}

fn optimise_source_multipass_using<C, F>(
    source: &str,
    max_iterations: usize,
    mut candidates_for: C,
    mut admit: F,
) -> (String, Vec<Optimisation>, usize)
where
    C: FnMut(&str) -> Vec<Optimisation>,
    F: FnMut(&str, Vec<Optimisation>) -> Vec<Optimisation>,
{
    let mut current = source.to_owned();
    let mut all: Vec<Optimisation> = Vec::new();
    let mut iterations = 0;
    for _ in 0..max_iterations {
        iterations += 1;
        let candidates = candidates_for(&current);
        let kept = admit(&current, candidates);
        if kept.is_empty() {
            break;
        }
        let (next, applied) = apply_optimisations_reporting(&current, &kept);
        all.extend(applied);
        if next == current {
            break;
        }
        current = next;
    }
    (current, all, iterations)
}

/// Iteratively optimise `source` until a fixpoint or `max_iterations` is
/// reached: each pass recompiles the rewritten source so optimisations
/// exposed by an earlier pass (constant folding enabling further folding /
/// dead-store removal) are discovered.  Returns `(final_source,
/// all_optimisations_applied)`.
#[must_use]
pub fn optimise_source_multipass(
    source: &str,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    max_iterations: usize,
) -> (String, Vec<Optimisation>) {
    let mut current = source.to_owned();
    let mut all: Vec<Optimisation> = Vec::new();
    for _ in 0..max_iterations {
        let opts = optimise_with_dialect(&current, registry, dialect);
        if opts.is_empty() {
            break;
        }
        let (next, applied) = apply_optimisations_reporting(&current, &opts);
        all.extend(applied);
        if next == current {
            break;
        }
        current = next;
    }
    (current, all)
}

#[cfg(test)]
mod tests;
