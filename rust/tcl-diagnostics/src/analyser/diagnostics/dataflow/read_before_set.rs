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

//! W210 and W213: the reads of each undefined def-use chain, and the guards, existence queries and barriers that excuse one.

use super::super::helpers::{UndefSuppression, block_dominated_by, collect_existence_guards};
use super::spelled_reads::{self, SpelledReads};
use super::{
    DeclaredReadProofs, ReadBeforeSetCtx, StartupReadFacts, StaticReadUseScope, rbs_read_option,
    rbs_trace_count, rbs_trace_enabled, rbs_trace_read, reportable, startup_read_facts,
    undefined_var_suggestion,
};
use crate::analyser::state::Analyser;
use crate::analyser::types::Severity;
use std::collections::HashSet;
use tcl_binding::command_binding::cfg::Terminator;
use tcl_binding::command_binding::ir::Statement;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_core_types::DiagCode;
use tcl_registry::value_transfer::{Existence, FactView};
use tcl_unit::compilation_unit::ExistencePoint;

/// The existence fact the read at `index` of `block` finds at `var`'s place:
/// the statement's own read, or — for the terminator, `index` -1
/// — the block's exit, as the unit's typed view
/// ([`tcl_unit::api::FunctionUnit::existence`]): `Pending`
/// where the run never reached it, and `Unavailable` below the deep tier or
/// past the complexity ceiling, neither of which is bound or unbound.
fn place_fact(
    fu: &tcl_unit::api::FunctionUnit,
    block: &str,
    index: i32,
    cell: &tcl_names::variable::VariableCellKey,
) -> FactView {
    let (Some(block), Some(symbol)) = (fu.cfg.block_id(block), fu.ssa.cell_symbol(cell)) else {
        return FactView::Pending;
    };
    let point = match usize::try_from(index) {
        Ok(index) => ExistencePoint::Before(block, index),
        Err(_) => ExistencePoint::Exit(block),
    };
    fu.existence(symbol, point)
}

/// Destruction at an original normal transfer, selected under the actual
/// function metadata. A spelling or reporting name cannot select this policy.
fn destroys_variable(
    fu: &tcl_unit::api::FunctionUnit,
    site: &tcl_lowering::def_use::UseSite,
    registry: tcl_registry::facts::FactView<'_>,
) -> Option<tcl_binding::registry_invocation::NormalTransferInvocation> {
    let block = fu.cfg.block_id(&site.block)?;
    let index = usize::try_from(site.statement_index).ok()?;
    let metadata = fu.invocation_metadata_context(registry)?;
    let tokens =
        tcl_lowering::ssa::SsaSourceView::at_statement(&fu.ssa, block, index).source_tokens()?;
    let selected =
        tcl_binding::registry_invocation::normal_transfer_invocation_with_metadata_context(
            registry,
            Some(metadata),
            tokens,
        )?;
    selected
        .variable_traits()
        .contains(tcl_registry::Traits::DESTROYS_VARIABLE)
        .then_some(selected)
}

/// Declaration source advice and a separately sealed possible static lookup.
#[derive(Clone, Copy)]
struct W210DeclarationReads<'a> {
    advice: Option<&'a tcl_binding::script_binds::AuthoredProcedureReadAdvice>,
    statics: Option<&'a StaticReadUseScope<'a>>,
    pub(super) scope_aliases: &'a HashSet<String>,
    constrained: &'a super::ConstrainedScripts<'a>,
    frame: super::constraint_guards::ReadFrame<'a>,
}

/// Facts used while recording the read sites of one undef def-use chain.
struct W210ChainCtx<'a> {
    pub(super) cell_facts: &'a super::super::helpers::DiagnosticCellFacts,
    pub(super) exists_guards: &'a [super::super::helpers::ExistenceGuard],
    pub(super) supp: &'a UndefSuppression,
    startup: StartupReadFacts,
    /// What the conditions of branches write, or tell of.
    conditions: &'a super::super::helpers::ConditionWrites,
}

impl Analyser {
    /// W210 + W213 — read-before-set / unset on possibly-undefined.
    ///
    /// Walks every
    /// version-0 chain (`DefKind::Parameter`) in `fu.def_use`
    /// — those are the synthetic defs the def-use builder
    /// emits when a variable is used without a preceding def.
    ///
    /// Distinguishes real proc parameters from synthetic RBS
    /// reads via `ir_proc.params`.  Only emits inside procedures
    /// (i.e. when `ir_proc` is `Some`) — top-level RBS needs the
    /// `globals_written_by_procs` filter.
    ///
    /// Per use site:
    ///
    /// - **Phi-incoming uses** are skipped — they sit at block
    ///   boundaries and don't anchor on a real statement.
    /// - **`unset` without `-nocomplain`** emits W213 (the more
    ///   specific code) instead of W210.  W213 message tells
    ///   the user to add `-nocomplain` rather than initialise
    ///   the variable.
    /// - **`safe_on_uninit` calls** that initialise the variable
    ///   themselves (it's in their `defs`) are skipped —
    ///   commands like `lappend` / `incr` / `dict set` safely
    ///   initialise an uninitialised variable.
    /// - Everything else emits W210 with the canonical
    ///   "read before set" message + optional "did you mean…?"
    ///   suggestion.
    pub(in super::super) fn emit_read_before_set_diagnostics(
        &mut self,
        fu: &tcl_unit::api::FunctionUnit,
        ir_proc: Option<&tcl_binding::command_binding::ir::Procedure>,
        ctx: &ReadBeforeSetCtx<'_>,
    ) -> HashSet<String> {
        rbs_trace_entry(fu, ir_proc);
        let exists_guards = collect_existence_guards(
            fu,
            self.analysis_context().commands().facts(),
            fu.source_lexer_config(),
        );
        let mut w210_min = self.definite_missing_read_spans(fu, ir_proc, ctx, &exists_guards);
        rbs_trace_count("physical_missing", w210_min.len());
        let original_image = tcl_lexer::SourceImage::document(&self.source);
        let declared_flow = match ir_proc {
            Some(procedure) => {
                self.declared_read_flow_for_procedure(fu, procedure, &original_image)
            }
            None => self.declared_read_flow_for_method(fu),
        };

        // Unknown writers retire physical absence proofs. Declaration advice
        // must establish a particular original read; ownership of the whole
        // body does not close an unknown option grammar or caller frame.
        let writes = fu.authored_name_writes(self.profile_registry().facts());
        if !writes.is_empty() {
            self.collect_reads_before_writes(fu, ctx, (&writes, &exists_guards), &mut w210_min);
            let potential = ir_proc.and_then(|procedure| {
                let declaration = rbs_read_option(
                    "read_recipe",
                    tcl_binding::script_binds::authored_procedure_read_advice(
                        &original_image,
                        procedure,
                        &self.result,
                        &self.analysis_context(),
                    ),
                )?;
                let proofs = DeclaredReadProofs {
                    exists_guards: &exists_guards,
                    proved: &w210_min,
                };
                rbs_read_option(
                    "potential_reads",
                    self.conditional_read_spans_for_purpose(
                        fu,
                        procedure,
                        &declaration,
                        rbs_read_option("required_flow", declared_flow.as_deref()),
                        ctx,
                        proofs,
                    ),
                )
            });
            self.suppress_declared_read_warnings(fu, ctx, declared_flow.as_deref(), &mut w210_min);
            self.collect_failed_helper_reads(fu, ir_proc, ctx, &mut w210_min);
            if let Some(procedure) = ir_proc {
                self.retain_reads_still_unset(fu, procedure, ctx, &mut w210_min);
                self.collect_reads_after_unset(fu, procedure, &mut w210_min);
            }
            rbs_trace_count("map_dynamic", w210_min.len());
            return self.emit_single_pass_reads(fu, ir_proc, ctx, w210_min, potential);
        }

        // An authored declaration can delimit a diagnostic read without
        // overriding unknown writes, accepted operand layouts or SSA origins.
        let declaration_advice =
            ir_proc.and_then(|procedure| self.authored_read_advice_for_procedure(procedure));

        // Physical namespace write advice retains exact keys. Authored
        // host-name advice remains separate in extra_known_defined.
        let physical: HashSet<String> = w210_min.keys().cloned().collect();
        let _chain_read_owners = self.collect_declared_chain_read_spans(
            fu,
            ir_proc,
            ctx,
            &exists_guards,
            declaration_advice.as_ref(),
            &mut w210_min,
        );
        self.retain_chain_reads(fu, ir_proc, ctx, &physical, &mut w210_min);
        self.collect_failed_helper_reads(fu, ir_proc, ctx, &mut w210_min);
        if let Some(procedure) = ir_proc {
            self.collect_unplaced_reads(fu, procedure, ctx, &exists_guards, &mut w210_min);
        }

        self.collect_opaque_loop_unset_reads(fu, &mut w210_min);
        self.collect_opaque_lifecycle_reads(
            fu,
            ir_proc.map_or(&[], |procedure| &procedure.params),
            ctx,
            &exists_guards,
            &mut w210_min,
        );

        let potential = declaration_advice.as_ref().and_then(|declaration| {
            let report = rbs_read_option("required_flow", declared_flow.as_deref());
            if report.is_none() && !fu.dynamic_names.writes {
                return None;
            }
            rbs_read_option(
                "potential_reads",
                self.conditional_read_spans_for_purpose(
                    fu,
                    ir_proc?,
                    declaration,
                    report,
                    ctx,
                    DeclaredReadProofs {
                        exists_guards: &exists_guards,
                        proved: &w210_min,
                    },
                ),
            )
        });
        self.suppress_declared_read_warnings(fu, ctx, declared_flow.as_deref(), &mut w210_min);
        rbs_trace_count("map_chain", w210_min.len());
        self.emit_single_pass_reads(fu, ir_proc, ctx, w210_min, potential)
    }

    pub(super) fn collect_declared_chain_read_spans<'a, 'b>(
        &mut self,
        fu: &'a tcl_unit::api::FunctionUnit,
        ir_proc: Option<&'b tcl_binding::command_binding::ir::Procedure>,
        ctx: &ReadBeforeSetCtx<'_>,
        exists_guards: &[super::super::helpers::ExistenceGuard],
        declaration_advice: Option<&tcl_binding::script_binds::AuthoredProcedureReadAdvice>,
        w210_min: &mut std::collections::HashMap<String, tcl_lexer::Span>,
    ) -> (Option<StaticReadUseScope<'a>>, HashSet<&'b str>) {
        let params_owned: HashSet<&str> = match ir_proc {
            Some(p) => p.params.iter().map(String::as_str).collect(),
            None => HashSet::new(),
        };
        let params = &params_owned;

        let alternatives = ir_proc
            .and_then(|procedure| self.static_read_alternatives(fu, procedure, ctx.original_unit));
        self.collect_chain_read_before_set_spans(
            fu,
            ctx,
            params,
            exists_guards,
            W210DeclarationReads {
                advice: declaration_advice,
                statics: alternatives.as_ref(),
                scope_aliases: ctx.scope_aliases,
                constrained: ctx.constrained,
                frame: ctx.frame(),
            },
            w210_min,
        );
        (alternatives, params_owned)
    }

    fn collect_chain_read_before_set_spans(
        &mut self,
        fu: &tcl_unit::api::FunctionUnit,
        ctx: &ReadBeforeSetCtx<'_>,
        params: &HashSet<&str>,
        exists_guards: &[super::super::helpers::ExistenceGuard],
        declaration: W210DeclarationReads<'_>,
        w210_min: &mut std::collections::HashMap<String, tcl_lexer::Span>,
    ) {
        use tcl_lowering::def_use::DefKind;

        // W210 fires **once per variable**, at the earliest read-before-set.
        // The def-use walk below
        // visits *every* version-0 use, so record the earliest passing span
        // per variable here and emit after the walk (W213, a distinct code,
        // stays inline).
        let conditions = self.condition_writes(fu);
        for chain in fu.def_use.chains.values() {
            let Some(physical_key) = fu.def_use.physical_value_key(&fu.ssa, chain.key) else {
                continue;
            };
            // Version-0 synthetic defs are the undef origin; an
            // `unset`-killed real version, and a phi version that can reach
            // an undef origin (one-branch `set` / try-handler merge), are
            // undef at their reads too — all flow through the same
            // suppression + emission logic below.
            if chain.definition.kind != DefKind::Parameter
                && !ctx.supp.killed.contains(&physical_key)
                && !ctx.supp.can_undef.contains(&physical_key)
            {
                continue;
            }
            let (cell_name, version) = &chain.key;
            let Some(symbol) = fu.def_use.symbol(&fu.ssa, *cell_name) else {
                continue;
            };
            let Some(cell_name) = fu.ssa.cell_key(symbol) else {
                continue;
            };
            let var = &*fu.ssa.written_name(symbol);
            if params.contains(var) {
                continue;
            }
            // Tcl 8.x's registry-declared `tcl_precision` read trace
            // recreates its value after `unset`; an eager startup binding
            // (for example argv) deliberately does not get this exemption.
            let startup = startup_read_facts(
                cell_name,
                *version,
                ctx.supp.killed.contains(&physical_key),
                ctx.initial_global,
                ctx.global_aliases,
                Some(self.analysis_context().context().authoring_query()),
                self.profile_registry().facts(),
            );
            if startup.lazy_read && ctx.supp.killed.contains(&physical_key) {
                continue;
            }
            // `SPECIAL_VARS` distinguishes recognised runtime-sensitive names
            // from the subset the default host actually makes readable before
            // user code. That entry fact belongs only to this document's
            // initial global frame and version zero: local shadows and a
            // version killed by `unset` are still genuine W210 reads.
            // An element read (`$arr(a)`) of an array whose *base* is
            // defined, aliased, or a parameter anywhere in the function
            // stays silent: which elements a dynamic write / whole-array
            // command created is not statically knowable. A write of another
            // literal element makes no more than that one (#3143). Policy
            // sets are base-keyed, so the base is checked for those too.
            let (base, element) = tcl_syntax::naming::split_array_name_braced(var, true);
            if element.is_some() {
                let base_defined = array_may_hold(fu, cell_name);
                if !ctx.supp.killed.contains(&physical_key)
                    && (base_defined
                        || params.contains(base)
                        || ctx.scope_aliases.contains(base)
                        || ctx.extra_known_defined.contains(base)
                        || ctx.supp.suppresses(base)
                        || self.writes_computed_element(fu, base))
                {
                    continue;
                }
            }
            // A fully-qualified read (`$::myVar`, `$ns::var`) explicitly
            // targets the global / a named namespace scope, whose definition
            // may live in another proc, another namespace, or — for a
            // multi-file project — another file entirely.  Single-unit
            // dataflow cannot see those writers, so an otherwise-unresolved
            // qualified read is conservatively exempt. A same-unit `unset`
            // records a killed chain, however, so it must still be reported.
            // The initial frame's own simple names are written here, so only
            // a spelling that names a namespace is exempt there.
            if (!ctx.initial_global || tcl_syntax::naming::is_qualified(var.as_bytes()))
                && cell_name.namespace_membership_for_advice().is_some()
                && !ctx.supp.killed.contains(&physical_key)
            {
                continue;
            }
            // A scope-aliased local (`global` / `variable` / `upvar` /
            // `namespace upvar` — literal *or* dynamic target) is bound to a
            // variable in another scope, so reading it is not read-before-set.
            // `upvar 1 $name local` and `upvar 1 outer local` are semantically
            // identical: both raise `can't read` only when the *caller*
            // variable is missing — a runtime condition, not a static one — so
            // the dynamic target is suppressed exactly like the literal one
            // (matching C Tcl and the "assume the may-run path does run" stance
            // the loop / cross-event passes already take). A known `unset` of
            // the alias wins over that conservative assumption; a genuinely
            // unrelated local is absent from `scope_aliases` and still fires.
            if ctx.scope_aliases.contains(var) && !ctx.supp.killed.contains(&physical_key) {
                continue;
            }
            if ctx.extra_known_defined.contains(var) {
                continue;
            }
            // `dict with`/`dict update` unpacking + qualified-`variable`
            // alias tails suppress version-0 reads of the unpacked / aliased
            // names (the `puts $a` inside `dict with d {…}` is not RBS).
            // Interproc constant propagation resolves an empty caller dict to
            // CONST("") (keys = ∅, not unknown), so the blanket variant fires
            // on a genuine missing-key read while still suppressing an
            // unknown-shape (mixed-caller / no-caller) dict.
            if ctx.supp.suppresses_read(var, &physical_key) {
                continue;
            }
            self.record_chain_w210_uses(
                fu,
                chain,
                &W210ChainCtx {
                    cell_facts: ctx.cell_facts,
                    exists_guards,
                    supp: ctx.supp,
                    startup,
                    conditions: &conditions,
                },
                declaration,
                w210_min,
            );
        }
    }

    /// Emits what `definite` and `potential` keep of the reads one run of each
    /// captured script misses, and answers the names of the definite ones.
    fn emit_single_pass_reads(
        &mut self,
        fu: &tcl_unit::api::FunctionUnit,
        ir_proc: Option<&tcl_binding::command_binding::ir::Procedure>,
        ctx: &ReadBeforeSetCtx<'_>,
        mut definite: std::collections::HashMap<String, tcl_lexer::Span>,
        mut potential: Option<std::collections::HashMap<String, tcl_lexer::Span>>,
    ) -> HashSet<String> {
        definite.retain(|name, read| {
            !self.set_out_of_sight(fu, ir_proc, ctx.initial_global, name, *read)
        });
        Self::retain_single_pass_reads(fu, ctx, &mut definite);
        let reported: HashSet<String> = definite.keys().cloned().collect();
        self.emit_w210_read_spans(definite, ctx);
        if let Some(potential) = &mut potential {
            potential.retain(|name, read| {
                !reported.contains(name)
                    && !self.set_out_of_sight(fu, ir_proc, ctx.initial_global, name, *read)
            });
            Self::retain_single_pass_reads(fu, ctx, potential);
            if !potential.is_empty() {
                let conditions = self.condition_writes(fu);
                potential.retain(|name, read| {
                    super::super::helpers::original_read_at_span(fu, *read).is_none_or(
                        |(value, block)| {
                            value.1 == 0
                                || ctx.supp.killed.contains(&value)
                                || !conditions.covers(name, &fu.ssa, block, true)
                        },
                    )
                });
            }
        }
        self.emit_declaration_potential_reads(potential);
        reported
    }

    pub(super) fn condition_writes(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
    ) -> super::super::helpers::ConditionWrites {
        let registry = self.profile_registry();
        super::super::helpers::collect_condition_writes(fu, |text| {
            spelled_reads::set_names(text, registry.facts(), self.lexer_config().nested())
        })
    }

    /// Leaves out the reads that miss their variable only in a second run of
    /// captured scripts, or after ones a constraint governs.
    fn retain_single_pass_reads(
        fu: &tcl_unit::api::FunctionUnit,
        ctx: &ReadBeforeSetCtx<'_>,
        reads: &mut std::collections::HashMap<String, tcl_lexer::Span>,
    ) {
        if ctx.supp.repeat_only_undef.is_empty() {
            return;
        }
        reads.retain(|_, span| {
            super::super::helpers::original_read_occurrence_at_span(fu, *span)
                .is_none_or(|value| !ctx.supp.repeat_only_undef.contains(&value))
        });
    }

    /// Whether `name` is where the interpreter records an error, read after a
    /// command that catches one.
    fn may_hold_a_caught_error(
        &self,
        ctx: &ReadBeforeSetCtx<'_>,
        name: &str,
        read: tcl_lexer::Span,
    ) -> bool {
        let registry = self.profile_registry();
        let plain = tcl_syntax::naming::without_leading_colons(name);
        let Some(profile) = registry.facts().profile() else {
            return false;
        };
        let dialect = tcl_native_model::InvocationDialect::of_profile(profile);
        (ctx.initial_global || plain != name)
            && tcl_registry::special_vars::native_error_storage(dialect)
                .is_some_and(|names| names.iter().any(|it| it.simple_name() == plain))
            && super::caught_errors::error_recorded_before(
                &self.source,
                (plain, ctx.initial_global),
                read.start(),
                registry.facts(),
                self.lexer_config(),
            )
    }

    pub(super) fn emit_w210_read_spans(
        &mut self,
        spans: std::collections::HashMap<String, tcl_lexer::Span>,
        ctx: &ReadBeforeSetCtx<'_>,
    ) {
        let mut entries: Vec<(String, tcl_lexer::Span)> = spans.into_iter().collect();
        entries.retain(|(name, read)| !self.may_hold_a_caught_error(ctx, name, *read));
        entries.sort_by_key(|(_, s)| s.start());
        for (var, span) in entries {
            rbs_trace_read("emit_read_map", &var, span);
            self.report_unset_read(&var, span, ctx.defined_vars);
        }
    }

    pub(super) fn report_unset_read(
        &mut self,
        var: &str,
        span: tcl_lexer::Span,
        defined: &HashSet<String>,
    ) {
        use std::fmt::Write as _;
        let mut message = format!("Variable '{var}' is read before it is set");
        if let Some(similar) = undefined_var_suggestion(var, defined) {
            let _ = write!(message, "; did you mean '{similar}'?");
        }
        self.result
            .diagnostics
            .push(crate::analyser::types::Diagnostic::new(
                DiagCode::W210,
                span,
                message,
                Severity::Warning,
            ));
    }

    /// Whether a statement of `fu` names an element of `array` whose key it
    /// computes, as `set a($n) 1` does. SSA defines no element for it.
    fn writes_computed_element(&self, fu: &tcl_unit::api::FunctionUnit, array: &str) -> bool {
        fu.cfg.blocks.values().any(|block| {
            let condition = match block.terminator {
                Some(Terminator::Branch { span, .. }) => span,
                _ => None,
            };
            block
                .statements
                .iter()
                .map(Statement::span)
                .chain(condition)
                .filter_map(|span| {
                    super::super::helpers::source_slice(&self.source, fu.abs_span(span))
                })
                .any(|text| names_computed_element(&text, array))
        })
    }

    /// Whether the function's text, too, reads `name` while it is not set.
    /// Once a command's identity is lost the SSA form defines nothing that
    /// command writes, so a chain alone does not show the name missing.
    pub(super) fn text_leaves_unset(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        ir_proc: Option<&tcl_binding::command_binding::ir::Procedure>,
        ctx: &ReadBeforeSetCtx<'_>,
        name: &str,
        read: tcl_lexer::Span,
    ) -> bool {
        self.text_view(fu, ir_proc, ctx, name, read).0
    }

    /// Whether the function's text sets `name` before it reads it, and not
    /// only by what may have done nothing.
    pub(super) fn text_sets(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        ir_proc: Option<&tcl_binding::command_binding::ir::Procedure>,
        ctx: &ReadBeforeSetCtx<'_>,
        name: &str,
        read: tcl_lexer::Span,
    ) -> bool {
        self.text_view(fu, ir_proc, ctx, name, read) == (false, false)
    }

    /// Whether the text leaves `name` unset at a read, and whether what sets
    /// it may do nothing.
    fn text_view(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        ir_proc: Option<&tcl_binding::command_binding::ir::Procedure>,
        ctx: &ReadBeforeSetCtx<'_>,
        name: &str,
        read: tcl_lexer::Span,
    ) -> (bool, bool) {
        let (text, at) = match ir_proc {
            Some(procedure) => {
                let Some(body) = self.text_of(fu, procedure) else {
                    return (true, false);
                };
                if self.declares_static(fu.abs_span(procedure.span), name) {
                    return (false, false);
                }
                (body, procedure.body_offset)
            }
            None if ctx.initial_global => (std::borrow::Cow::Borrowed(&*self.source), 0),
            None => return (true, false),
        };
        let registry = self.profile_registry();
        let sets_by_name = |head: &str, naming| self.setting_in_caller(head, naming, name);
        let skips = |script| ctx.constrained.never_runs(self, ctx.frame(), script);
        let mut spelled = SpelledReads::new(name, registry.facts(), self.lexer_config(), false)
            .with_procedures(&sets_by_name)
            .without(&skips)
            .with_imports(ctx.constrained.shipped.as_ref())
            .with_loops_that_run(!super::declared_reads::passes_a_loop_by(fu))
            .vouching();
        let unset = spelled
            .first_unset(&text, fu.abs_span(tcl_lexer::Span::new(at, at)).start())
            .is_some()
            // Or it is in a script the walk does not follow, and nothing the
            // walk followed sets the name or ends the function ahead of it.
            || spelled.knows_nothing_before(read)
                && super::super::helpers::source_slice(&self.source, read)
                    .is_some_and(|text| !is_unclosed_reference(&text, self.lexer_config()))
                && spelled.left_after().is_none_or(|end| read.start() < end);
        (unset, spelled.is_set_only_perhaps())
    }

    /// Whether `read` is the first the procedure's text makes of `name` while
    /// it is not set, with no chain to say more.
    pub(super) fn text_misses(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        procedure: &tcl_binding::command_binding::ir::Procedure,
        name: &str,
        read: tcl_lexer::Span,
    ) -> bool {
        let Some(body) = &procedure.body_source else {
            return false;
        };
        let sets_by_name = |head: &str, naming| self.setting_in_caller(head, naming, name);
        let at = tcl_lexer::Span::new(procedure.body_offset, procedure.body_offset);
        SpelledReads::new(
            name,
            self.profile_registry().facts(),
            self.lexer_config(),
            false,
        )
        .with_procedures(&sets_by_name)
        .first_unset(body, fu.abs_span(at).start())
        .is_some_and(|first| first.start() == read.start())
            && !self.declares_static(fu.abs_span(procedure.span), name)
    }

    /// Whether the function's text sets `name` ahead of `read` where the SSA
    /// form does not look: in a procedure that sets it for its caller, called
    /// in a script the text catches (#3084), or in a template. How far such a
    /// call came before it failed is not known, so the read is not reported.
    pub(super) fn set_out_of_sight(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        ir_proc: Option<&tcl_binding::command_binding::ir::Procedure>,
        initial_global: bool,
        name: &str,
        read: tcl_lexer::Span,
    ) -> bool {
        let (text, at) = match ir_proc {
            Some(procedure) => match &procedure.body_source {
                Some(body) => (body.as_str(), procedure.body_offset),
                None => return false,
            },
            None if initial_global => (&*self.source, 0),
            None => return false,
        };
        let registry = self.profile_registry();
        // A function analysed for each of its calls has no chains of its own.
        let chains = &fu.def_use.chains;
        let perhaps_set = chains.is_empty()
            || chains
                .keys()
                .any(|&(symbol, version)| version != 0 && &*fu.ssa.written_name(symbol) == name);
        let sets_by_name = |head: &str, naming| match self.setting_in_caller(head, naming, name) {
            spelled_reads::Setting::ByName if perhaps_set && self.links_names_in_a_loop(head) => {
                spelled_reads::Setting::OutOfSight
            }
            setting => setting,
        };
        let mut spelled = SpelledReads::new(name, registry.facts(), self.lexer_config(), false)
            .with_procedures(&sets_by_name);
        let unset = spelled.first_unset(text, fu.abs_span(tcl_lexer::Span::new(at, at)).start());
        (spelled.was_helped() || spelled.took_a_first_pass())
            && unset.is_none_or(|unset| read.start() < unset.start())
            && !spelled.knows_nothing_before(read)
    }

    /// Whether a call spelled `head` may set its caller's `name`.
    pub(super) fn setting_in_caller(
        &self,
        head: &str,
        naming: spelled_reads::Naming,
        name: &str,
    ) -> spelled_reads::Setting {
        use spelled_reads::{Naming, Setting};
        let tail = |name: &str| tcl_syntax::naming::key_holder_and_tail(name).1.to_owned();
        let wanted = tail(head);
        let mut own = self
            .result
            .all_procs
            .iter()
            .filter(|(name, _)| tail(name) == wanted)
            .map(|(_, procedure)| procedure)
            .peekable();
        let named = match naming {
            Naming::Word => true,
            Naming::Listed => own.peek().is_some(),
            Naming::No => {
                let rules =
                    tcl_syntax::word_rules::WordValueRules::from_config(&self.lexer_config());
                own.flat_map(|procedure| &procedure.params)
                    .filter_map(|formal| formal.default_value.as_deref())
                    .any(|names| {
                        let names = names
                            .strip_prefix('{')
                            .and_then(|names| names.strip_suffix('}'))
                            .unwrap_or(names);
                        rules
                            .split_list(names)
                            .is_ok_and(|names| names.iter().any(|it| it == name))
                    })
            }
        };
        let by_name = named && self.may_set_in_caller(head, None);
        if (by_name || self.may_set_in_caller(head, Some(name)))
            && self.may_leave_its_frame(head, &mut std::collections::HashSet::new())
        {
            Setting::OutOfSight
        } else if by_name {
            Setting::ByName
        } else if self.may_set_in_caller(head, Some(name)) {
            Setting::Spelled
        } else {
            Setting::No
        }
    }

    /// Whether a call spelled `head` may set a variable of its caller's: no
    /// procedure here answers to it, or one that does spells a command that
    /// reaches another frame, itself or through the procedures it names. Where
    /// the call does not name the variable, that body must spell it `unnamed`.
    fn may_set_in_caller(&self, head: &str, unnamed: Option<&str>) -> bool {
        self.may_set_through(head, unnamed, &mut std::collections::HashSet::new())
    }

    fn may_set_through(
        &self,
        head: &str,
        unnamed: Option<&str>,
        seen: &mut std::collections::HashSet<String>,
    ) -> bool {
        let tail = |name: &str| tcl_syntax::naming::key_holder_and_tail(name).1.to_owned();
        let registry = self.profile_registry();
        let runs_in_another_frame = |word: &str| {
            registry.facts().frame_effect(word).is_some() || self.replaces_its_frame(word)
        };
        let head = tail(head);
        if !seen.insert(head.clone()) {
            return false;
        }
        let mut bodies = self
            .result
            .all_procs
            .iter()
            .filter(|(name, _)| tail(name) == head)
            .map(|(_, procedure)| procedure.body_span)
            .peekable();
        if bodies.peek().is_none() {
            return unnamed.is_none();
        }
        bodies.any(|body| {
            super::super::helpers::body_slice(&self.source, body).is_none_or(|text| {
                let words = || text.split(|c: char| !c.is_alphanumeric() && c != '_');
                let spelled = unnamed.is_none_or(|name| words().any(|word| word == name));
                let global = unnamed.is_some_and(|name| {
                    spelled_reads::writes_global(
                        &text,
                        name,
                        registry.facts(),
                        self.lexer_config().nested(),
                        0,
                    )
                });
                let gives_up = || {
                    super::spelled_reads::leaves_before_writing(
                        &text,
                        registry.facts(),
                        self.lexer_config(),
                        &|head| self.own_command_ending(head),
                    )
                };
                (global
                    || words().any(|word| {
                        spelled && runs_in_another_frame(word)
                            || self.result.all_procs.keys().any(|name| tail(name) == word)
                                && self.may_set_through(word, unnamed, seen)
                    }))
                    && !gives_up()
            })
        })
    }

    /// Whether a procedure of the document that answers to `head` spells both a
    /// loop and a command that reaches another frame. The SSA form has such a
    /// call set its names only perhaps; advice counts on the loop to run.
    fn links_names_in_a_loop(&self, head: &str) -> bool {
        let tail = |name: &str| tcl_syntax::naming::key_holder_and_tail(name).1.to_owned();
        let head = tail(head);
        let registry = self.profile_registry();
        self.result
            .all_procs
            .iter()
            .filter(|(name, _)| tail(name) == head)
            .filter_map(|(_, procedure)| {
                super::super::helpers::body_slice(&self.source, procedure.body_span)
            })
            .any(|text| {
                let words = || text.split(|c: char| !c.is_alphanumeric() && c != '_');
                words().any(|word| registry.facts().frame_effect(word).is_some())
                    && words().any(|word| {
                        registry.facts().get(word).is_some_and(|spec| {
                            spec.traits.contains(tcl_registry::Traits::HAS_LOOP_BODY)
                        })
                    })
            })
    }

    /// Whether a procedure of the document that answers to `head`, or one it
    /// names, spells a command that takes over its frame.
    fn may_leave_its_frame(
        &self,
        head: &str,
        seen: &mut std::collections::HashSet<String>,
    ) -> bool {
        let tail = |name: &str| tcl_syntax::naming::key_holder_and_tail(name).1.to_owned();
        let head = tail(head);
        if !seen.insert(head.clone()) {
            return false;
        }
        self.result
            .all_procs
            .iter()
            .filter(|(name, _)| tail(name) == head)
            .filter_map(|(_, procedure)| {
                super::super::helpers::body_slice(&self.source, procedure.body_span)
            })
            .any(|text| {
                text.split(|c: char| !c.is_alphanumeric() && c != '_')
                    .any(|word| {
                        self.replaces_its_frame(word)
                            || self.result.all_procs.keys().any(|name| tail(name) == word)
                                && self.may_leave_its_frame(word, seen)
                    })
            })
    }

    fn replaces_its_frame(&self, word: &str) -> bool {
        self.profile_registry()
            .facts()
            .get(word)
            .is_some_and(|spec| spec.traits.contains(tcl_registry::Traits::REPLACES_FRAME))
    }

    /// How a call of `head` ends where a procedure of the document answers it.
    pub(super) fn own_command_ending(&self, head: &str) -> Option<spelled_reads::Ending> {
        self.own_ending(head, &mut std::collections::HashSet::new())
    }

    fn own_ending(
        &self,
        head: &str,
        seen: &mut std::collections::HashSet<String>,
    ) -> Option<spelled_reads::Ending> {
        use spelled_reads::Ending;
        let tail = |name: &str| tcl_syntax::naming::key_holder_and_tail(name).1.to_owned();
        let head = tail(head);
        let bodies: Vec<_> = self
            .result
            .all_procs
            .iter()
            .filter(|(name, _)| tail(name) == head)
            .map(|(_, procedure)| procedure.body_span)
            .collect();
        if bodies.is_empty() {
            return None;
        }
        if !seen.insert(head) {
            return Some(Ending::Unknown);
        }
        let registry = self.profile_registry();
        let seen = std::cell::RefCell::new(seen);
        let fails = bodies.into_iter().all(|body| {
            super::super::helpers::body_slice(&self.source, body).is_some_and(|text| {
                spelled_reads::always_raises(
                    &text,
                    registry.facts(),
                    self.lexer_config(),
                    &|head| self.own_ending(head, &mut seen.borrow_mut()),
                )
            })
        });
        Some(if fails {
            Ending::Fails
        } else {
            Ending::Unknown
        })
    }

    /// Whether the procedure declared at `span` lists `name` among its static
    /// variables (Jim), which hold a value from one call to the next.
    pub(super) fn declares_static(&self, span: tcl_lexer::Span, name: &str) -> bool {
        let Some(text) = super::super::helpers::source_slice(&self.source, span) else {
            return false;
        };
        let registry = self.profile_registry();
        let rules = self.word_rules();
        tcl_source::segment::segment_commands_with_offset_and_config(&text, 0, self.lexer_config())
            .iter()
            .filter_map(|command| command.texts.split_first())
            .any(|(head, args)| {
                let words: Vec<&str> = args.iter().map(String::as_str).collect();
                registry
                    .facts()
                    .arg_indices_for_role(head, &words, tcl_registry::ArgRole::StaticVarList)
                    .into_iter()
                    .filter_map(|index| words.get(index))
                    .flat_map(|list| rules.split_list_tolerant(list))
                    .any(|entry| {
                        rules
                            .split_list_tolerant(&entry)
                            .first()
                            .is_some_and(|n| n == name)
                    })
            })
    }

    /// Record the earliest read-before-set span for one undef def-use chain
    /// (and emit any W213 `unset`-without-`-nocomplain`).  Walks the chain's
    /// uses, skipping phi-incoming pseudo-uses, auto-creating read-modify-write
    /// targets, existence-guarded reads, and use sites that safely initialise
    /// the variable; survivors update `w210_min` with the earliest read span.
    #[allow(clippy::too_many_lines)] // one pass keeps W210's ordered exemptions and evidence together
    fn record_chain_w210_uses(
        &mut self,
        fu: &tcl_unit::api::FunctionUnit,
        chain: &tcl_lowering::def_use::DefUseChain,
        ctx: &W210ChainCtx<'_>,
        declaration: W210DeclarationReads<'_>,
        w210_min: &mut std::collections::HashMap<String, tcl_lexer::Span>,
    ) {
        use tcl_binding::command_binding::ir::Statement;
        use tcl_lowering::def_use::UseKind;

        let Some(physical_key) = fu.def_use.physical_value_key(&fu.ssa, chain.key) else {
            return;
        };
        let (cell_name, _) = &chain.key;
        let Some(symbol) = fu.def_use.symbol(&fu.ssa, *cell_name) else {
            return;
        };
        let Some(cell_name) = fu.ssa.cell_key(symbol) else {
            return;
        };
        let var = &*fu.ssa.written_name(symbol);
        for use_site in &chain.uses {
            if matches!(use_site.kind, UseKind::PhiIncoming) {
                continue;
            }
            // A terminator whose read has no version of its own uses them all.
            if use_site.kind == UseKind::Terminator
                && fu
                    .ssa
                    .block_id(&use_site.block)
                    .and_then(|block| fu.ssa.blocks.get(&block)?.exit_versions.get(&symbol))
                    .is_some_and(|&version| version != 0 && version != chain.key.1)
            {
                continue;
            }
            // A `UseClass::Quoted` use is carried only by a brace-quoted word
            // the statement does not substitute (`puts {$y}` prints `$y` and
            // reads nothing). The use exists so liveness stays conservative
            // about a word that may be evaluated later; it is not a read
            // here, so it can never be read-*before*-set.
            if use_site.class == tcl_lowering::ssa::UseClass::Quoted {
                continue;
            }
            // A definition its statement left untouched holds the prior
            // version on the paths the solver's outcome runs, and only there:
            // a read in a block that outcome makes unreachable — the match
            // arm of a `regexp` that never matches — reads a written value.
            if ctx.supp.preserved_undef.contains(&physical_key)
                && fu
                    .cfg
                    .block_id(&use_site.block)
                    .is_none_or(|id| !fu.sccp.executable_blocks.contains(&id))
            {
                continue;
            }
            // A branch on what the same statement set may tell whether it wrote
            // this one too (`set rc [catch {set fd [open $f]}]; if {!$rc} …`).
            if ctx.supp.can_undef.contains(&physical_key)
                && fu
                    .cfg
                    .block_id(&use_site.block)
                    .is_some_and(|block| ctx.conditions.covers(var, &fu.ssa, block, true))
            {
                continue;
            }
            // An after-loop read of a variable the loop body defines on every
            // iteration is not read-before-set (see
            // `UndefSuppression::loop_entry_only_undef`): we assume a may-run
            // loop runs, matching C Tcl. A read *inside* the loop body still
            // fires.
            if ctx.supp.after_loop_defined(&physical_key, &use_site.block) {
                continue;
            }
            // A read at or after an `expr` substitution's write of the name.
            if fu.cfg.block_id(&use_site.block).is_some_and(|block| {
                ctx.supp.written_by_substitution_before(
                    var,
                    &fu.ssa,
                    block,
                    use_site.statement_index,
                )
            }) {
                continue;
            }
            // A name the entry binding still holds on some path, read after code
            // the module cannot see: the code may have set it, as a sourced file
            // or a command the module does not define may set a global.
            if ctx.supp.rests_on_entry(&physical_key, &fu.ssa)
                && fu.cfg.block_id(&use_site.block).is_some_and(|block| {
                    ctx.supp
                        .unseen_call_before(&fu.ssa, block, use_site.statement_index, false)
                })
            {
                continue;
            }
            if written_under_another_key(fu, symbol, use_site) {
                continue;
            }
            let Some(block) = fu.cfg.block_by_name(&use_site.block) else {
                continue;
            };
            let (span, stmt_opt): (tcl_lexer::Span, Option<&Statement>) =
                if use_site.statement_index == -1 {
                    let Some(span) = block
                        .terminator
                        .as_ref()
                        .and_then(tcl_binding::command_binding::cfg::Terminator::span)
                    else {
                        continue;
                    };
                    (fu.abs_span(span), None)
                } else {
                    let Ok(idx) = usize::try_from(use_site.statement_index) else {
                        continue;
                    };
                    let Some(stmt) = block.statements.get(idx) else {
                        continue;
                    };
                    (fu.abs_span(stmt.span()), Some(stmt))
                };
            if span.is_empty() || declaration.advice.is_some_and(|advice| !advice.owns(span)) {
                continue;
            }
            // The effects a statement's substitutions state read each name
            // they may write, so the store before stays live where the write
            // does not happen (`set rc [catch {set fd [open $f]}]`); that use
            // is no read the source makes (#2323), unless the text has one.
            let word_effects = matches!(
                stmt_opt.and_then(Statement::synthetic_marker),
                Some(tcl_binding::command_binding::ir::SyntheticMarker::WordEffects(_))
            );
            let spelled = word_effects
                .then(|| self.spelled_value_read(span, var, false))
                .flatten();
            if spelled.is_none()
                && let Some(Statement::Call { defs, .. }) = stmt_opt
                && (word_effects
                    || matches!(
                        stmt_opt.and_then(Statement::synthetic_marker),
                        Some(tcl_binding::command_binding::ir::SyntheticMarker::Condition)
                    ))
                && defs.iter().any(|defined| defined == var)
            {
                continue;
            }
            // `array set a {…}` uses every element of `a`, and reads none.
            if var.ends_with(')')
                && matches!(stmt_opt, Some(Statement::Call { .. }))
                && self.spelled_value_read(span, var, false).is_none()
            {
                continue;
            }
            let Some(use_id) = fu.ssa.block_id(&use_site.block) else {
                continue;
            };
            let use_index = usize::try_from(use_site.statement_index).unwrap_or(usize::MAX);
            let source_view =
                tcl_lowering::ssa::SsaSourceView::at_statement(&fu.ssa, use_id, use_index);
            if source_view.owns_activation_cell(symbol) == Some(false)
                && !super::super::helpers::original_read_cells_at(
                    &fu.ssa,
                    (use_id, use_index),
                    cell_name,
                    self.profile_registry().facts(),
                )
                .contains(cell_name)
            {
                continue;
            }
            if super::super::helpers::read_has_cell_fact(
                fu,
                (use_id, use_index),
                cell_name,
                &ctx.cell_facts.known_defined,
                self.profile_registry().facts(),
            ) {
                continue;
            }
            if use_site.class == tcl_lowering::ssa::UseClass::Name
                && let Some(statement @ (Statement::AssignValue { .. } | Statement::Call { .. })) =
                    stmt_opt
                && super::super::helpers::original_argument_use_has_no_read(
                    fu,
                    statement,
                    (use_id, use_index),
                    cell_name,
                    self.profile_registry().facts(),
                )
            {
                continue;
            }
            if let Ok(index) = usize::try_from(use_site.statement_index) {
                let tokens = tcl_lowering::ssa::SsaSourceView::at_statement(&fu.ssa, use_id, index)
                    .source_tokens();
                let array_read = tokens
                    .into_iter()
                    .flat_map(|tokens| &tokens.facts.variable_accesses)
                    .filter(|access| {
                        fu.ssa
                            .read_reference_at(
                                use_id,
                                index,
                                &access.source,
                                &access.original_spelling,
                            )
                            .is_some_and(|read| fu.ssa.cell_key(read.symbol) == Some(cell_name))
                    })
                    .any(|access| {
                        super::super::helpers::original_read_is_live_array_scalar(
                            access,
                            self.profile_registry().facts(),
                        )
                    });
                if array_read {
                    continue;
                }
            }
            // A `$var` read inside an opaque body-role script that also
            // defines `var` earlier in the same script reads that script's
            // *own* local, not the outer variable — so it is not a read of an
            // undefined outer name. `interp eval PATH { set x 1; expr {$x + 1}
            // }` runs its body in a child interpreter whose statements are
            // never flattened into this function's CFG, leaving the whole
            // script scanned as one `Statement::Barrier` value: the `$x` read
            // and the body-local `set x` collapse onto that single statement,
            // so the version-0 chain shows a read with no visible def and
            // W210 would false-fire. This is the only place the body-local
            // write is visible.
            if !stmt_opt.is_some_and(|stmt| is_opaque_loop(stmt, self.profile_registry().facts()))
                && barrier_body_locally_sets(
                    stmt_opt,
                    var,
                    &self.source,
                    &self.result,
                    &self.analysis_context(),
                    tcl_lowering::ssa::SsaSourceView::at_statement(&fu.ssa, use_id, use_index)
                        .source_tokens(),
                )
            {
                continue;
            }
            if stmt_opt.is_some_and(|stmt| {
                writes_ahead_of_its_arms(
                    stmt,
                    var,
                    cell_name,
                    source_view.source_tokens(),
                    self.profile_registry().facts(),
                )
            }) {
                continue;
            }
            // A statement the lowering synthesised to carry an effect — the
            // `<cond>` placeholder holding a branch condition's substitution
            // reads, or `<word-effects>` holding a word's — has no source
            // word to anchor a read at: its span is the whole `if` or the whole
            // host statement. And the reads it carries are precisely the
            // existence-tolerant ones — `[info exists x]` is the idiom for a
            // name that may be unset, `[incr n]` creates its target on 8.5+ —
            // so a read recorded there is not evidence of a read-before-set.
            // Recording them made W210 fire on
            // `if {[info exists q]} {…} else {…}`, which tclsh runs cleanly
            // (#2132).
            if spelled.is_none() && stmt_opt.is_some_and(statement_is_synthetic_effect) {
                continue;
            }
            // Skip the existence-query word itself and
            // reads narrowed by an enclosing `[info exists X]` guard.
            if is_existence_query_word(
                stmt_opt,
                cell_name,
                ctx.exists_guards,
                fu,
                use_site,
                self.analysis_context().commands().facts(),
            ) {
                continue;
            }
            if use_site.kind == tcl_lowering::def_use::UseKind::VariableName
                && stmt_opt.is_some_and(|stmt| {
                    substitution_unbinds(stmt, var, fu, self.profile_registry().facts())
                })
            {
                continue;
            }
            // An unbind of the place — a command the registry declares
            // `DESTROYS_VARIABLE`, under the spelling the source uses —
            // reads the existence fact where it runs: W213 is
            // definite on an unbound place, "may not exist" on a may-bound
            // one, and nothing on a bound one or where the run computed no
            // fact. The `-nocomplain` form raises nothing, so it reports
            // neither W213 nor, since destroying is no read, W210.
            if let Some(Statement::Call { tokens, .. }) = stmt_opt
                && let Some(selected) =
                    destroys_variable(fu, use_site, self.profile_registry().facts())
            {
                let targets = selected.variable_roles();
                if (0..selected.argument_count()).any(|ordinal| {
                    !targets.iter().any(|(index, _)| *index == ordinal)
                        && selected.argument_literal(ordinal).as_deref() == Some("-nocomplain")
                }) {
                    continue;
                }
                // Another file or the host may have set a global.
                if declaration.frame.initial_global && chain.key.1 == 0
                    || self.set_by_earlier_phase(fu, var, span.start())
                {
                    continue;
                }
                let Some(fact) = reportable(&place_fact(
                    fu,
                    &use_site.block,
                    use_site.statement_index,
                    cell_name,
                )) else {
                    continue;
                };
                // Eager startup bindings (`argv`, `tcl_version`, …) already
                // exist when their first `unset` runs. A lazy read trace is
                // different: its first `unset` still errors until an earlier
                // actual read has materialised its value in this block.
                if ctx.startup.initially_bound
                    || (ctx.startup.lazy_read
                        && chain.uses.iter().any(|prior| {
                            prior.block == use_site.block
                                && prior.statement_index >= 0
                                && prior.statement_index < use_site.statement_index
                                && prior.class != tcl_lowering::ssa::UseClass::Quoted
                        }))
                {
                    continue;
                }
                let message = if fact == Existence::Unbound {
                    format!(
                        "Variable '{var}' does not exist here; \
                         use 'unset -nocomplain' to suppress the error",
                    )
                } else {
                    format!(
                        "Variable '{var}' may not exist; \
                         use 'unset -nocomplain' to suppress the error",
                    )
                };
                // Narrow the squiggle to the offending variable word (so
                // `unset a b c` flags only the missing name), and attach a
                // quick fix that inserts `-nocomplain` right after `unset` —
                // the same fix the LSP layer synthesises, carried on the
                // diagnostic itself so every editor surfaces it uniformly.
                let (diag_span, fixes) = w213_span_and_fix(fu, tokens.as_ref(), var, span);
                self.result.diagnostics.push(
                    crate::analyser::types::Diagnostic::new(
                        DiagCode::W213,
                        diag_span,
                        message,
                        Severity::Warning,
                    )
                    .with_fixes(fixes),
                );
                continue;
            }
            // A use site that itself safely initialises the variable
            // (`safe_on_uninit` calls like `lappend`/`dict set`, or an
            // `incr` of its own target) is not read-before-set.
            if use_site_safe_initialises(
                stmt_opt,
                fu,
                use_site,
                cell_name,
                self.profile_registry().facts(),
            ) {
                continue;
            }
            // This is an ordinary initial read, not the destructive `unset`
            // target handled above.  Its startup fact is registry-owned and
            // applies to the initial global frame, a qualified global, or a
            // registry-declared global alias — never a same-named local.
            if ctx.startup.readable {
                continue;
            }
            // The existence rung has the last word: a read at a place
            // bound there, or where the run computed no fact, is no
            // read-before-set.
            if reportable(&place_fact(
                fu,
                &use_site.block,
                use_site.statement_index,
                cell_name,
            ))
            .is_none()
            {
                continue;
            }
            // Anchor at the `$var` read token; fall back to the command
            // span when the read is nested inside a quoted/compound word.
            let read_span = if use_index == usize::MAX
                && matches!(
                    block.terminator.as_ref(),
                    Some(tcl_binding::command_binding::cfg::Terminator::Branch { .. })
                )
                || super::super::helpers::expression_at(fu, (use_id, use_index)).is_some()
            {
                let original: Vec<_> = source_view
                    .source_tokens()
                    .into_iter()
                    .flat_map(|tokens| &tokens.facts.variable_accesses)
                    .filter(|access| {
                        source_view
                            .read_reference(&access.source, &access.original_spelling)
                            .map_or_else(
                                || {
                                    super::super::helpers::original_read_cell(
                                        access,
                                        self.profile_registry().facts(),
                                    )
                                    .as_ref()
                                        == Some(cell_name)
                                },
                                |read| fu.ssa.cell_key(read.symbol) == Some(cell_name),
                            )
                    })
                    .collect();
                let surviving = original
                    .iter()
                    .filter_map(|access| {
                        let read = fu.abs_span(access.source.span);
                        let guarded = super::super::helpers::original_read_cell(
                            access,
                            self.profile_registry().facts(),
                        )
                        .is_some_and(|cell| {
                            super::super::helpers::original_condition_read_is_guarded(
                                fu,
                                (use_id, use_index),
                                read,
                                &cell,
                                self.profile_registry().facts(),
                            )
                        });
                        (!guarded).then_some(read)
                    })
                    .min_by_key(|span| span.start());
                if !original.is_empty() && surviving.is_none() {
                    continue;
                }
                surviving.unwrap_or_else(|| self.narrow_to_read_var(span, var).unwrap_or(span))
            } else {
                self.narrow_to_read_var(span, var).unwrap_or(span)
            };
            // Only this exact use's own activation can have the alternate
            // static lookup. Explicit foreign/up-frame reads and missing point
            // contexts survive; later surviving uses still enter the minimum.
            let own_activation = source_view.owns_activation_cell(symbol);
            let native_alternative = own_activation == Some(true)
                && matches!(
                    cell_name,
                    tcl_names::variable::VariableCellKey::Activation { simple, .. }
                        if simple.as_bytes() == var.as_bytes()
                )
                && !declaration.scope_aliases.contains(var)
                && declaration.statics.is_some_and(|alternatives| {
                    fu.ssa
                        .point_contexts
                        .as_ref()
                        .and_then(|points| points.context_before(use_id, use_index))
                        .is_some_and(|context| {
                            alternatives
                                .may_select_static_in_declared_frame(var, read_span, context)
                        })
                });
            let static_alternative = native_alternative
                || (!declaration.scope_aliases.contains(var)
                    && declaration.statics.is_some_and(|alternatives| {
                        alternatives.may_select_direct_source_read(
                            source_view,
                            symbol,
                            var,
                            read_span,
                        )
                    }));
            #[cfg(debug_assertions)]
            if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_RBS_SOURCE_OWNER").is_some() {
                let storage_kind = match cell_name.root() {
                    tcl_names::variable::VariableCellKey::Authored(_) => "authored",
                    tcl_names::variable::VariableCellKey::Activation { .. } => "activation",
                    _ => "other",
                };
                eprintln!(
                    "RBS_READ_OWNER stage=static_lookup_at_use name={var} storage_kind={storage_kind} own_activation={own_activation:?} native_alternative={native_alternative} static_alternative={static_alternative} use_class={:?} use_kind={:?} statement_index={}",
                    use_site.class, use_site.kind, use_site.statement_index,
                );
                if let Some(alternatives) = declaration.statics {
                    alternatives.source.trace_static_read_cell(cell_name, var);
                }
            }
            if static_alternative {
                continue;
            }
            // A name the statement's own text never reads: an existence query
            // nested in an expression, or a global its callee asks about. A read
            // proved inside the statement already has the closer anchor.
            let read_span = if read_span == span
                && (use_site.kind == UseKind::VariableName
                    || stmt_opt
                        .is_some_and(|stmt| is_opaque_loop(stmt, self.profile_registry().facts())))
            {
                if w210_min.get(var).is_some_and(|proved| {
                    span.start() <= proved.start() && proved.end() <= span.end()
                }) {
                    continue;
                }
                let Some(read) = self.spelled_value_read(span, var, false) else {
                    continue;
                };
                read
            } else {
                read_span
            };
            if self.set_by_earlier_phase(fu, var, read_span.start())
                || declaration
                    .constrained
                    .may_bind(self, declaration.frame, var, read_span)
            {
                continue;
            }
            rbs_trace_read("chain_candidate", var, read_span);
            w210_min
                .entry(var.to_owned())
                .and_modify(|s| {
                    // One proved inside this read is anchored closer.
                    if read_span.start() < s.start() && read_span.end() < s.end() {
                        *s = read_span;
                    }
                })
                .or_insert(read_span);
        }
    }
}

/// Whether anything in `fu` may make `element`, other than writes of the
/// array's other elements that name them.
fn array_may_hold(
    fu: &tcl_unit::api::FunctionUnit,
    element: &tcl_names::variable::VariableCellKey,
) -> bool {
    let is_array = |symbol: tcl_lowering::ssa::Symbol| {
        fu.ssa
            .cell_key(symbol)
            .is_none_or(|cell| element.is_member_of(cell))
    };
    let is_other = |array: tcl_lowering::ssa::Symbol, symbol: tcl_lowering::ssa::Symbol| {
        fu.ssa.cell_key(symbol).is_some_and(|cell| {
            cell != element
                && fu
                    .ssa
                    .cell_key(array)
                    .is_some_and(|array| cell.is_member_of(array))
        })
    };
    fu.ssa.blocks.values().any(|block| {
        block.statements.iter().any(|statement| {
            let defines = || statement.defs.keys().copied();
            let writes_it = defines().any(|symbol| fu.ssa.cell_key(symbol) == Some(element));
            defines().any(|array| {
                is_array(array) && (writes_it || !defines().any(|symbol| is_other(array, symbol)))
            })
        })
    })
}

/// Whether `text` spells `array(…)` with a computed key, other than to read it.
fn names_computed_element(text: &str, array: &str) -> bool {
    text.match_indices(array).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let key = text[at + array.len()..]
            .strip_prefix('(')
            .and_then(|rest| rest.split_once(')'))
            .map(|(key, _)| key);
        !before.is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '$'))
            && !text[..at].ends_with("${")
            && key.is_some_and(|key| key.contains(['$', '[']))
    })
}

/// Whether the read at `use_site` follows a write of the same name that the
/// SSA form keyed to another storage. The walk stops placing names in a frame
/// after a statement it knows to fail, and the read is keyed by its spelling.
fn written_under_another_key(
    fu: &tcl_unit::api::FunctionUnit,
    symbol: tcl_lowering::ssa::Symbol,
    use_site: &tcl_lowering::def_use::UseSite,
) -> bool {
    if !matches!(
        fu.ssa.cell_key(symbol),
        Some(tcl_names::variable::VariableCellKey::Authored(_))
    ) {
        return false;
    }
    let Some(block) = fu.ssa.block_id(&use_site.block) else {
        return false;
    };
    let before = usize::try_from(use_site.statement_index).unwrap_or(usize::MAX);
    let name = fu.ssa.written_name(symbol);
    fu.ssa.blocks.iter().any(|(&id, data)| {
        let statements = if id == block {
            &data.statements[..before.min(data.statements.len())]
        } else if block_dominated_by(&fu.ssa, block, id) {
            &data.statements[..]
        } else {
            return false;
        };
        statements.iter().any(|statement| {
            statement
                .defs
                .keys()
                .any(|&other| other != symbol && fu.ssa.written_name(other) == name)
        })
    })
}

/// Whether `stmt` is a loop whose body the CFG keeps as text.
pub(super) fn is_opaque_loop(
    stmt: &Statement,
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    matches!(
        stmt,
        Statement::Barrier { command, args, .. }
            if spelled_reads::is_loop(
                command,
                &args.iter().map(String::as_str).collect::<Vec<_>>(),
                registry,
            )
    )
}

/// Whether `stmt` is a case command that writes `var` ahead of the arm it runs,
/// as `switch -regexp -matchvar var` does, and reads it in no word of its own.
fn writes_ahead_of_its_arms(
    stmt: &Statement,
    var: &str,
    storage: &tcl_names::variable::VariableCellKey,
    tokens: Option<&tcl_binding::command_binding::ir::CommandTokens>,
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    let Statement::Barrier { command, args, .. } = stmt else {
        return false;
    };
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let Some((case, layout)) =
        registry.case_invocation(command, &words, registry.own_surface_query())
    else {
        return false;
    };
    words[..layout.subject_index.unwrap_or(0)]
        .windows(2)
        .any(|pair| case.value_options_require_regex.contains(&pair[0]) && pair[1] == var)
        && tokens.is_some_and(|tokens| {
            !tokens.facts.variable_accesses.iter().any(|access| {
                super::super::helpers::original_read_cell(access, registry).as_ref()
                    == Some(storage)
            })
        })
}

/// Synthetic effect statements have no original argv for a diagnostic anchor,
/// save the one that evaluates the words of a call that runs scripts.
fn statement_is_synthetic_effect(stmt: &Statement) -> bool {
    use tcl_binding::command_binding::ir::SyntheticMarker;
    stmt.synthetic_marker()
        .is_some_and(|marker| marker != SyntheticMarker::EvaluatedArguments)
}

/// Suppress a lexical body read when unchanged conditional source advice
/// owns the name in its own frame. This proves no executed store or successor
/// value. Opaque foreign bodies retain their separate lexical suppression.
pub(super) fn barrier_body_locally_sets(
    stmt: Option<&Statement>,
    var: &str,
    source: &str,
    analysis: &crate::analyser::AnalysisResult,
    context: &tcl_registry::model::ContextRegistry,
    original_tokens: Option<&tcl_binding::command_binding::ir::CommandTokens>,
) -> bool {
    let registry = context.commands();
    let Some(config) = analysis.body_lexer_config else {
        return false;
    };
    let Some(tokens) = original_tokens else {
        return false;
    };
    if tcl_binding::registry_invocation::source_structure::original_segment_for_tokens(
        source, analysis, tokens,
    )
    .is_none()
    {
        return false;
    }
    if !matches!(stmt, Some(Statement::Barrier { .. })) {
        return false;
    }
    let Some(words) =
        tcl_binding::registry_invocation::source_structure::original_registry_words_for_tokens(
            source, analysis, tokens,
        )
    else {
        return false;
    };
    let Some(input) = analysis.resolved_input.as_ref() else {
        return false;
    };
    let metadata = tcl_binding::registry_invocation::InvocationMetadataContext::for_source_input(
        registry.facts(),
        input,
        config,
        Some(input.unit_profile()),
    );
    let Some(binding) = tokens.source_binding() else {
        return false;
    };
    let Some(footprint) =
        binding.original_materialized_footprint(tokens, source, registry.facts(), metadata)
    else {
        return false;
    };
    // Possible local ownership uses the selected installer's source world.
    // Ordinary interpolation supplies no binding; an unavailable child table
    // cannot borrow this installer's command descriptors or aliases.
    let root = tcl_syntax::naming::split_element_ref(var).map_or(var, |(root, _)| root);
    words
        .source_script_bodies_for(
            context,
            tcl_binding::registry_invocation::OriginalSourceScriptPurpose::PotentialEvaluation,
        )
        .iter()
        .any(|body| {
            let names = footprint.body_name_ownership(body);
            names
                .names
                .iter()
                .chain(&names.read_names)
                .any(|name| name == root)
        })
}

/// Variables this statement queries *only for
/// existence* (`info exists X` / `array exists X`, whether a bare call
/// or a `[...]` command substitution inside an assignment / argument).
/// Such a reference is not a value read, so it must not raise W210.
fn existence_query_cells(
    stmt: &Statement,
    registry: tcl_registry::facts::FactView<'_>,
    config: tcl_lexer::LexerConfig,
    metadata: Option<tcl_binding::registry_invocation::InvocationMetadataContext<'_>>,
) -> Vec<tcl_names::variable::VariableCellKey> {
    let Some(tokens) = stmt.tokens() else {
        return Vec::new();
    };
    let mut queries = Vec::new();
    if let Some(query) =
        tcl_binding::existence_query::in_tokens_for_diagnostics_with_metadata_context(
            tokens, registry, metadata,
        )
    {
        queries.push(query);
    }
    for call in tcl_binding::native::checked_lifted_calls(tokens, config).unwrap_or_default() {
        if let Some(nested) = call.tokens.as_ref()
            && let Some(query) =
                tcl_binding::existence_query::in_tokens_for_diagnostics_with_metadata_context(
                    nested, registry, metadata,
                )
        {
            queries.push(query);
        }
    }
    let mut names = Vec::new();
    for (query, context) in queries {
        // Asking about an element does not read its array either.
        if let Some((array, _)) = tcl_syntax::naming::split_element_ref(&query.var) {
            names.push((array.to_owned(), std::sync::Arc::clone(&context)));
        }
        names.push((query.var, context));
    }
    if let tcl_binding::command_binding::ir::Statement::Call { args, .. } = stmt
        && let Some(array) =
            tcl_binding::existence_query::computed_element_array_with_metadata_context(
                tokens, args, registry, metadata,
            )
        && let Some(binding) = tokens.source_binding()
    {
        names.push((
            array.to_owned(),
            std::sync::Arc::clone(&binding.variable_context),
        ));
    }
    names
        .into_iter()
        .filter_map(|(name, context)| {
            let place =
                tcl_binding::var_resolve::resolve_literal_place(&name, &context, false, registry);
            tcl_binding::var_resolve::canonical_place_key(&place)
        })
        .collect()
}

/// Variables an existence query inside a fused expression statement names
/// (`set flag [expr {![info exists X]}]`): no value read either.
fn expression_existence_cells(
    stmt: &Statement,
    parent: Option<&tcl_binding::command_binding::ir::CommandTokens>,
    registry: tcl_registry::facts::FactView<'_>,
    config: tcl_lexer::LexerConfig,
    metadata: Option<tcl_binding::registry_invocation::InvocationMetadataContext<'_>>,
) -> Vec<tcl_names::variable::VariableCellKey> {
    use tcl_expr::ast::ExprNode;
    let (Statement::AssignExpr {
        expr,
        expr_base: Some(base),
        ..
    }
    | Statement::ExprEval {
        expr,
        expr_base: Some(base),
        ..
    }) = stmt
    else {
        return Vec::new();
    };
    let Some(parent) = parent else {
        return Vec::new();
    };
    let mut cells = Vec::new();
    let mut pending = vec![expr];
    while let Some(node) = pending.pop() {
        match node {
            ExprNode::Command { .. } => {
                if let Some((query, context)) =
                    tcl_binding::existence_query::in_expr_for_diagnostics_at_with_metadata_context(
                        node, *base, parent, registry, config, metadata,
                    )
                {
                    let place = tcl_binding::var_resolve::resolve_literal_place(
                        &query.var, &context, false, registry,
                    );
                    cells.extend(tcl_binding::var_resolve::canonical_place_key(&place));
                }
            }
            ExprNode::Binary { left, right, .. } => pending.extend([&**left, &**right]),
            ExprNode::Unary { operand, .. } => pending.push(operand),
            ExprNode::Ternary {
                condition,
                true_branch,
                false_branch,
            } => pending.extend([&**condition, &**true_branch, &**false_branch]),
            ExprNode::Call { args, .. } => pending.extend(args.iter()),
            _ => {}
        }
    }
    cells
}

/// Whether a `[…]` substitution of `stmt` unbinds `var`: a nested command
/// the registry declares `DESTROYS_VARIABLE` names it. Destroying is no read,
/// so the host statement has no read-before-set of that name.
fn substitution_unbinds(
    stmt: &Statement,
    var: &str,
    fu: &tcl_unit::api::FunctionUnit,
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    let (Some(tokens), Some(metadata)) = (stmt.tokens(), fu.invocation_metadata_context(registry))
    else {
        return false;
    };
    tcl_binding::native::checked_lifted_calls(tokens, fu.source_lexer_config())
        .unwrap_or_default()
        .iter()
        .filter_map(|call| call.tokens.as_ref())
        .filter_map(|nested| {
            tcl_binding::registry_invocation::normal_transfer_invocation_with_metadata_context(
                registry,
                Some(metadata),
                nested,
            )
        })
        .any(|selected| {
            selected
                .variable_traits()
                .contains(tcl_registry::Traits::DESTROYS_VARIABLE)
                && selected
                    .variable_roles()
                    .iter()
                    .any(|(index, _)| selected.argument_literal(*index).as_deref() == Some(var))
        })
}

/// True when a read of `var` is the word of an existence query in the
/// statement itself (`info exists var`), which W210 never reports.
fn is_existence_query_word(
    stmt_opt: Option<&Statement>,
    cell: &tcl_names::variable::VariableCellKey,
    exists_guards: &[super::super::helpers::ExistenceGuard],
    fu: &tcl_unit::api::FunctionUnit,
    use_site: &tcl_lowering::def_use::UseSite,
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    let ssa = &fu.ssa;
    let Some(use_id) = ssa.block_id(&use_site.block) else {
        return false;
    };
    let index = usize::try_from(use_site.statement_index).unwrap_or(usize::MAX);
    if use_site.kind == tcl_lowering::def_use::UseKind::VariableName
        && let Some(stmt) = stmt_opt
        && (existence_query_cells(
            stmt,
            registry,
            fu.source_lexer_config(),
            fu.invocation_metadata_context(registry),
        )
        .iter()
        .any(|query| query == cell)
            || expression_existence_cells(
                stmt,
                tcl_lowering::ssa::SsaSourceView::at_statement(ssa, use_id, index).source_tokens(),
                registry,
                fu.source_lexer_config(),
                fu.invocation_metadata_context(registry),
            )
            .contains(cell))
    {
        return true;
    }
    let original_cells =
        super::super::helpers::original_read_cells_at(ssa, (use_id, index), cell, registry);
    exists_guards.iter().any(|(guarded, block)| {
        (original_cells.contains(guarded) || ssa.point_contexts.is_none() && guarded == cell)
            && block_dominated_by(ssa, use_id, *block)
    })
}

/// True when a read of `var` at this use-site statement is in fact a safe
/// self-initialisation, not a read-before-set: a `safe_on_uninit` call (e.g.
/// `lappend`/`dict set`/`append`) that defines `var`, or an `incr` of its own
/// target (which initialises an unset var to 0 in Tcl 8.5+).
fn use_site_safe_initialises(
    stmt: Option<&Statement>,
    fu: &tcl_unit::api::FunctionUnit,
    use_site: &tcl_lowering::def_use::UseSite,
    cell: &tcl_names::variable::VariableCellKey,
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    let safe = match stmt {
        Some(Statement::Call { safe_on_uninit, .. } | Statement::Incr { safe_on_uninit, .. }) => {
            *safe_on_uninit
        }
        _ => false,
    };
    if !safe || use_site.kind != tcl_lowering::def_use::UseKind::VariableName {
        return false;
    }
    let Some(block) = fu.cfg.block_id(&use_site.block) else {
        return false;
    };
    let Ok(index) = usize::try_from(use_site.statement_index) else {
        return false;
    };
    fu.original_definition_places(block, index, registry)
        .iter()
        .any(|place| tcl_binding::var_resolve::canonical_place_key(place).as_ref() == Some(cell))
}

/// Compute W213's diagnostic span and quick fix for an `unset` of a
/// possibly-missing `var`.
///
/// The span narrows to the offending variable's own word (so `unset a b c`
/// squiggles just the missing name), falling back to the whole-command `span`
/// when the tokens aren't available or the name can't be located. The fix
/// inserts ` -nocomplain` immediately after the `unset` command word — a
/// zero-width insertion — turning `unset x` into `unset -nocomplain x`.
fn w213_span_and_fix(
    fu: &tcl_unit::api::FunctionUnit,
    tokens: Option<&tcl_binding::command_binding::ir::CommandTokens>,
    var: &str,
    span: tcl_lexer::Span,
) -> (tcl_lexer::Span, Vec<tcl_model::diagnostic::CodeFix>) {
    let Some(toks) = tokens else {
        return (span, Vec::new());
    };
    // Narrow to the argument word whose text is this variable (argv[0] is the
    // `unset` command word, so the names start at index 1).
    let diag_span = toks
        .argv_texts
        .iter()
        .zip(&toks.argv)
        .skip(1)
        .find(|(text, _)| text.as_str() == var)
        .map_or(span, |(_, &word)| fu.abs_span(word));
    // Insert ` -nocomplain` right after the `unset` word.
    let fixes = toks.argv.first().map_or_else(Vec::new, |&cmd_word| {
        let at = fu.abs_span(cmd_word).end();
        vec![tcl_model::diagnostic::CodeFix {
            span: tcl_lexer::Span::new(at, at),
            new_text: " -nocomplain".to_string(),
            description: "Add '-nocomplain' to unset".to_string(),
            // W213: `-nocomplain` stops `unset` raising on a missing variable.
            // Suppressing that error is the point of the fix, and a program
            // relying on it (a `catch`ed probe) observes the change.
            safety: tcl_model::diagnostic::FixSafety::BehaviourHardening,
        }]
    });
    (diag_span, fixes)
}

fn rbs_trace_entry(
    fu: &tcl_unit::api::FunctionUnit,
    ir_proc: Option<&tcl_binding::command_binding::ir::Procedure>,
) {
    if rbs_trace_enabled() {
        eprintln!(
            "RBS_READ_OWNER stage=entry procedure={} dynamic_writes={} body_kind={:?}",
            ir_proc.is_some(),
            fu.dynamic_names.writes,
            ir_proc.map(|procedure| procedure.body_kind)
        );
    }
}

/// Whether `text` stops at a reference with no closer, which Tcl refuses before
/// it reads anything.
fn is_unclosed_reference(text: &str, config: tcl_lexer::LexerConfig) -> bool {
    text.match_indices('$')
        .any(|(at, _)| tcl_lexer::scan_var_ref(text.as_bytes(), at, config).is_err())
}
