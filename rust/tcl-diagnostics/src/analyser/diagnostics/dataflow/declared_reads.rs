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

//! Reads of declared variables that the SSA form does not carry: static alternatives, conditional occurrences and definitely missing contents.

use super::super::helpers::block_dominated_by;
use super::{
    DeclaredReadProofs, ReadBeforeSetCtx, StaticReadUseScope, function_declaration_flow,
    rbs_read_option, rbs_trace_read, startup_read_facts,
};
use crate::analyser::state::Analyser;
use crate::analyser::types::Severity;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_core_types::DiagCode;
use tcl_registry::value_transfer::{DomainFact, Existence, FactView};
use tcl_syntax::naming::var_reference_for_style;
use tcl_unit::compilation_unit::ExistencePoint;

impl Analyser {
    pub(super) fn static_read_alternatives<'a>(
        &self,
        fu: &'a tcl_unit::api::FunctionUnit,
        procedure: &tcl_binding::command_binding::ir::Procedure,
        unit: Option<&tcl_unit::api::CompilationUnit>,
    ) -> Option<StaticReadUseScope<'a>> {
        let registry = self.profile_registry();
        let input = fu.source_metadata_input()?;
        fu.invocation_metadata_context(registry.facts())?;
        let source = rbs_read_option(
            "static_lookup_alternatives",
            unit.and_then(|unit| {
                unit.original_native_declaration_static_read_alternatives(fu, registry.facts())
            }),
        )?;
        source
            .matches_original_procedure(
                procedure,
                &tcl_lexer::SourceImage::document(&self.source),
                input,
            )
            .then_some(())?;
        Some(StaticReadUseScope {
            ssa: &fu.ssa,
            source,
        })
    }

    pub(super) fn declared_read_flow_for_procedure(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        procedure: &tcl_binding::command_binding::ir::Procedure,
        original_image: &tcl_lexer::SourceImage,
    ) -> Option<std::sync::Arc<tcl_binding::command_binding::DeclarationFlowReport>> {
        rbs_read_option(
            "function_flow",
            function_declaration_flow(
                fu,
                procedure,
                original_image,
                self.profile_registry().facts(),
            ),
        )
        .or_else(|| {
            rbs_read_option(
                "fallback_read_flow",
                self.head_identities
                    .source_bindings_ref()
                    .original_procedure_read_flow(
                        procedure,
                        original_image,
                        self.profile_registry().facts(),
                        self.result.resolved_input.as_ref()?,
                    ),
            )
        })
    }

    /// The declared reads of a method that runs as a procedure, by the source of
    /// that procedure.
    pub(super) fn declared_read_flow_for_method(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
    ) -> Option<std::sync::Arc<tcl_binding::command_binding::DeclarationFlowReport>> {
        let module = &fu.procedure_form()?.module;
        let image = tcl_lexer::SourceImage::document(module.source.try_text().ok()?);
        self.declared_read_flow_for_procedure(fu, module.procedures.values().next()?, &image)
    }

    pub(super) fn authored_read_advice_for_procedure(
        &self,
        procedure: &tcl_binding::command_binding::ir::Procedure,
    ) -> Option<tcl_binding::script_binds::AuthoredProcedureReadAdvice> {
        rbs_read_option(
            "read_recipe",
            tcl_binding::script_binds::authored_procedure_read_advice(
                &procedure.body.executed_source.as_ref().map_or_else(
                    || tcl_lexer::SourceImage::document(&self.source),
                    |source| source.origin.source_image().clone(),
                ),
                procedure,
                &self.result,
                &self.analysis_context(),
            ),
        )
    }

    pub(super) fn emit_declaration_potential_reads(
        &mut self,
        potential: Option<std::collections::HashMap<String, tcl_lexer::Span>>,
    ) {
        if let Some(potential) = potential {
            let mut potential: Vec<_> = potential.into_iter().collect();
            potential.sort_by_key(|(_, span)| span.start());
            for (name, span) in potential {
                rbs_trace_read("emit_declared_potential", &name, span);
                self.result.diagnostics.push(crate::analyser::types::Diagnostic::new(
                    DiagCode::W210, span,
                    format!("Variable '{name}' may be read before it is set in the declared local frame"),
                    Severity::Warning,
                ));
            }
        }
    }

    /// Original declared reads absent from physical SSA remain conditional
    /// diagnostic occurrences. This projection neither defines a variable nor
    /// withdraws unknown writers, dispatch or callback alternatives.
    pub(super) fn declaration_potential_read_spans(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        procedure: &tcl_binding::command_binding::ir::Procedure,
        declaration: &tcl_binding::script_binds::AuthoredProcedureReadAdvice,
        report: &tcl_binding::command_binding::DeclarationFlowReport,
        ctx: &ReadBeforeSetCtx<'_>,
        proofs: DeclaredReadProofs<'_>,
    ) -> Option<std::collections::HashMap<String, tcl_lexer::Span>> {
        let DeclaredReadProofs {
            exists_guards,
            proved,
        } = proofs;
        if !report
            .owns_original_procedure(procedure, &tcl_lexer::SourceImage::document(&self.source))
        {
            return None;
        }
        let alternatives = self.static_read_alternatives(fu, procedure, ctx.original_unit);
        let captures = !super::super::helpers::unconstrained_lifecycles(&fu.cfg).is_empty();
        let mut reads = std::collections::HashMap::new();
        let occurrences = report.declared_absence_warning_occurrences();
        // An element read reports under its element name; its array base at
        // the same span is the same read.
        let element_read_at = |name: &str, span: tcl_lexer::Span| {
            proved
                .iter()
                .map(|(key, &at)| (key.as_str(), at))
                .chain(occurrences.iter().map(|(key, &at)| (key.as_str(), at)))
                .any(|(key, at)| {
                    at == span
                        && tcl_syntax::naming::split_element_ref(key)
                            .is_some_and(|(root, _)| root == name)
                })
        };
        for (name, &span) in occurrences {
            #[cfg(debug_assertions)]
            if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_RBS_SOURCE_OWNER").is_some() {
                eprintln!(
                    "RBS_READ_OWNER stage=declared_absence_candidate name={name} span={span:?}"
                );
            }
            if !declaration.owns(span)
                || !report.allows_declared_absence_warning(name, span)
                || alternatives
                    .as_ref()
                    .is_some_and(|alternative| alternative.may_select_static(name, span))
                || proved.contains_key(name)
                || element_read_at(name, span)
                || ctx.scope_aliases.contains(name)
                || report.has_declared_alias(name)
                || ctx.supp.suppresses(name)
                || ctx.extra_known_defined.contains(name)
                || self.is_set_by_a_loop(fu, ctx, name, span)
                || super::super::helpers::original_read_cannot_be_undefined_at_span(
                    fu,
                    span,
                    self.profile_registry().facts(),
                )
            {
                continue;
            }
            let value = super::super::helpers::original_read_occurrence_at_span(fu, span);
            let killed = value
                .as_ref()
                .is_some_and(|value| ctx.supp.killed.contains(value));
            let counted = value
                .as_ref()
                .is_some_and(|value| value.1 != 0 && !ctx.supp.can_undef.contains(value));
            if counted && captures {
                continue;
            }
            // A read in an arm the CFG keeps as text has no value to follow,
            // and a value from such an arm does not say whether the arm ran.
            if counted && self.text_sets(fu, Some(procedure), ctx, name, span)
                || value.is_none() && !self.text_leaves_unset(fu, Some(procedure), ctx, name, span)
            {
                continue;
            }
            let guarded = !killed
                && fu.ssa.blocks.iter().any(|(&block, data)| {
                    data.statements.iter().enumerate().any(|(index, _)| {
                        let view =
                            tcl_lowering::ssa::SsaSourceView::at_statement(&fu.ssa, block, index);
                        view.source_tokens().is_some_and(|tokens| {
                            tokens.facts.variable_accesses.iter().any(|access| {
                                let original = fu.abs_span(access.source.span);
                                original.start() <= span.start()
                                    && span.end() <= original.end()
                                    && super::super::helpers::original_read_cell(
                                        access,
                                        self.profile_registry().facts(),
                                    )
                                    .is_some_and(|cell| {
                                        exists_guards.iter().any(|(guard, dominator)| {
                                            guard == &cell
                                                && block_dominated_by(&fu.ssa, block, *dominator)
                                        })
                                    })
                            })
                        })
                    })
                });
            if !guarded {
                reads.insert(name.clone(), span);
            }
        }
        Some(reads)
    }

    /// Whether a loop that is taken to run sets what is read at `span`, as its
    /// variable or in its body.
    fn is_set_by_a_loop(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        ctx: &ReadBeforeSetCtx<'_>,
        name: &str,
        span: tcl_lexer::Span,
    ) -> bool {
        super::super::helpers::original_read_at_span(fu, span)
            .and_then(|((cell, version), block)| {
                Some(((fu.ssa.cell_symbol(&cell)?, version), block))
            })
            .or_else(|| {
                fu.cfg.blocks.iter().find_map(|(&block, data)| {
                    let returned = fu.abs_span(data.terminator.as_ref()?.span()?);
                    if returned.start() > span.start() || span.end() > returned.end() {
                        return None;
                    }
                    let symbol = fu.ssa.var_symbol_at_terminator(block, name)?;
                    let version = version_ahead(fu, symbol, (block, usize::MAX))?;
                    Some(((symbol, version), block))
                })
            })
            .or_else(|| self.value_read_at(fu, span))
            .is_some_and(|(read, block)| {
                self.is_a_loop_variable(fu, read) || set_by_its_loop(fu, ctx, read, block)
            })
    }

    /// The value a command's word reads at `span`, and the block that reads it.
    pub(super) fn value_read_at(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        span: tcl_lexer::Span,
    ) -> Option<(
        (tcl_lowering::ssa::Symbol, tcl_lowering::ssa::Version),
        tcl_binding::command_binding::cfg::BlockId,
    )> {
        let registry = self.profile_registry();
        fu.ssa.blocks.iter().find_map(|(&block, data)| {
            (0..data.statements.len()).find_map(|index| {
                let view = tcl_lowering::ssa::SsaSourceView::at_statement(&fu.ssa, block, index);
                self.own_accesses(fu, block, index, view.source_tokens()?)
                    .into_iter()
                    .filter(|access| fu.abs_span(access.source.span) == span)
                    .find_map(|access| {
                        let cell =
                            super::super::helpers::original_read_cell(access, registry.facts());
                        let read = view.read_reference(&access.source, &access.original_spelling);
                        Some((value_read(fu, read, cell.as_ref(), (block, index))?, block))
                    })
            })
        })
    }

    /// Whether a `foreach` binds what is read. After the loop it is missing only
    /// if the list was empty; a loop that may run is taken to run.
    fn is_a_loop_variable(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        (symbol, version): (tcl_lowering::ssa::Symbol, tcl_lowering::ssa::Version),
    ) -> bool {
        use tcl_binding::command_binding::ir::Statement;
        let version = fu.ssa.binding_version(symbol, version);
        let rules = tcl_syntax::word_rules::WordValueRules::from_config(&self.lexer_config());
        fu.ssa.blocks.iter().any(|(&block, data)| {
            let binds = data
                .statements
                .iter()
                .enumerate()
                .any(|(index, statement)| {
                    statement.defs.get(&symbol) == Some(&version)
                        && fu.cfg.blocks.get(&block).is_some_and(|block| {
                            matches!(
                                block.statements.get(index),
                                Some(Statement::Call {
                                    foreach_groups: Some(_),
                                    ..
                                })
                            )
                        })
                });
            binds && !super::super::helpers::foreach_header_provably_empty(fu, block, rules)
        })
    }

    /// Keep existing flow-report projection and source-only occurrences distinct.
    pub(super) fn conditional_read_spans_for_purpose(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        procedure: &tcl_binding::command_binding::ir::Procedure,
        declaration: &tcl_binding::script_binds::AuthoredProcedureReadAdvice,
        report: Option<&tcl_binding::command_binding::DeclarationFlowReport>,
        ctx: &ReadBeforeSetCtx<'_>,
        proofs: DeclaredReadProofs<'_>,
    ) -> Option<std::collections::HashMap<String, tcl_lexer::Span>> {
        match report {
            Some(report) => self.declaration_potential_read_spans(
                fu,
                procedure,
                declaration,
                report,
                ctx,
                proofs,
            ),
            None => self.original_declared_source_potential_reads(
                fu,
                procedure,
                declaration,
                ctx,
                proofs,
            ),
        }
    }

    /// Add source-owned conditional occurrences without lending report facts to
    /// physical warning suppression or other diagnostic families.
    fn original_declared_source_potential_reads(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        procedure: &tcl_binding::command_binding::ir::Procedure,
        declaration: &tcl_binding::script_binds::AuthoredProcedureReadAdvice,
        ctx: &ReadBeforeSetCtx<'_>,
        proofs: DeclaredReadProofs<'_>,
    ) -> Option<std::collections::HashMap<String, tcl_lexer::Span>> {
        let input = fu.source_metadata_input()?;
        let registry = self.profile_registry();
        fu.invocation_metadata_context(registry.facts())?;
        let image = tcl_lexer::SourceImage::document(&self.source);
        let occurrences = fu.ssa.blocks.iter().find_map(|(&block, data)| {
            (0..data.statements.len())
                .chain(std::iter::once(usize::MAX))
                .find_map(|index| {
                    let tokens =
                        tcl_lowering::ssa::SsaSourceView::at_statement(&fu.ssa, block, index)
                            .source_tokens()?;
                    tokens
                        .source_binding()?
                        .original_declared_procedure_read_occurrences(
                            tokens,
                            input,
                            procedure,
                            &image,
                            registry.facts(),
                        )
                })
        })?;
        let DeclaredReadProofs {
            exists_guards,
            proved,
        } = proofs;
        let mut reads = std::collections::HashMap::new();
        for (name, &span) in occurrences.occurrences() {
            if !declaration.owns(span)
                || proved.contains_key(name)
                || ctx.scope_aliases.contains(name)
                || ctx.supp.suppresses(name)
                || ctx.extra_known_defined.contains(name)
                || super::super::helpers::original_read_cannot_be_undefined_at_span(
                    fu,
                    span,
                    registry.facts(),
                )
            {
                continue;
            }
            let killed = super::super::helpers::original_read_occurrence_at_span(fu, span)
                .is_some_and(|value| ctx.supp.killed.contains(&value));
            let guarded = !killed
                && fu.ssa.blocks.iter().any(|(&block, data)| {
                    data.statements.iter().enumerate().any(|(index, _)| {
                        let view =
                            tcl_lowering::ssa::SsaSourceView::at_statement(&fu.ssa, block, index);
                        view.source_tokens().is_some_and(|tokens| {
                            tokens.facts.variable_accesses.iter().any(|access| {
                                let original = fu.abs_span(access.source.span);
                                original.start() <= span.start()
                                    && span.end() <= original.end()
                                    && super::super::helpers::original_read_cell(
                                        access,
                                        registry.facts(),
                                    )
                                    .is_some_and(|cell| {
                                        exists_guards.iter().any(|(guard, dominator)| {
                                            guard == &cell
                                                && block_dominated_by(&fu.ssa, block, *dominator)
                                        })
                                    })
                            })
                        })
                    })
                });
            if !guarded {
                reads.insert(name.clone(), span);
            }
        }
        Some(reads)
    }

    fn original_read_startup_readable(
        &self,
        access: &tcl_binding::command_binding::SourceVariableAccess,
        read_cell: Option<&tcl_names::variable::VariableCellKey>,
        read_reference: Option<tcl_lowering::ssa::SsaReadReference>,
        killed: bool,
        ctx: &ReadBeforeSetCtx<'_>,
    ) -> bool {
        let registry = self.profile_registry();
        let registry = registry.facts();
        let incoming = access.context_alternatives().iter().all(|context| {
            let place = access.place_in_context(context, registry);
            context.contents_origin(&place) == tcl_binding::var_resolve::ContentsOrigin::Incoming
        });
        read_cell.is_some_and(|cell| {
            let version = read_reference.and_then(|read| read.version).unwrap_or(0);
            let facts = startup_read_facts(
                cell,
                version,
                killed,
                ctx.initial_global,
                ctx.global_aliases,
                Some(self.analysis_context().context().authoring_query()),
                registry,
            );
            facts.lazy_read || incoming && facts.readable
        })
    }

    /// Whether `read` is in scripts the host may repeat, which name the
    /// variable after it and not ahead of it: only a second run can miss it.
    fn missing_only_when_repeated(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        ctx: &ReadBeforeSetCtx<'_>,
        name: &str,
        read: tcl_lexer::Span,
    ) -> bool {
        let base = tcl_syntax::naming::key_tail(super::constraint_guards::base(name));
        let part = |c: char| c.is_alphanumeric() || c == '_';
        let names = |start: u32, end: u32| {
            let span = tcl_lexer::Span::new(start, end);
            super::super::helpers::source_slice(&self.source, span).is_some_and(|text| {
                text.match_indices(base).any(|(at, _)| {
                    !text[..at].ends_with(|c| part(c) || c == '$')
                        && !text[at + base.len()..].starts_with(part)
                })
            })
        };
        ctx.supp
            .repeated_scripts
            .iter()
            .map(|&scripts| fu.abs_span(scripts))
            .filter(|scripts| scripts.start() <= read.start() && read.end() <= scripts.end())
            .any(|scripts| {
                !names(scripts.start(), read.start()) && names(read.end(), scripts.end())
            })
    }

    fn reference_is_among(
        fu: &tcl_unit::api::FunctionUnit,
        versions: &rustc_hash::FxHashSet<(
            tcl_names::variable::VariableCellKey,
            tcl_lowering::ssa::Version,
        )>,
        read_reference: Option<tcl_lowering::ssa::SsaReadReference>,
    ) -> bool {
        read_reference.is_some_and(|read| {
            read.version.is_some_and(|version| {
                fu.ssa
                    .cell_key(read.symbol)
                    .is_some_and(|cell| versions.contains(&(cell.clone(), version)))
            })
        })
    }

    /// The existence rung has the last word: a place the solver proves bound
    /// at a read, or never reaches, is not missing, whatever the merged alternatives say (an
    /// `info exists` fold removes the edge the unbound alternative arrives
    /// on). So is one that only a second run of captured scripts misses.
    /// `index` is the statement, or `usize::MAX` for the terminator.
    fn read_is_proven_bound(
        fu: &tcl_unit::api::FunctionUnit,
        ctx: &ReadBeforeSetCtx<'_>,
        read_reference: Option<tcl_lowering::ssa::SsaReadReference>,
        block: tcl_binding::command_binding::cfg::BlockId,
        index: usize,
    ) -> bool {
        let point = if index == usize::MAX {
            ExistencePoint::Exit(block)
        } else {
            ExistencePoint::Before(block, index)
        };
        if Self::reference_is_among(fu, &ctx.supp.repeat_only_undef, read_reference) {
            return true;
        }
        read_reference.is_some_and(|read| match fu.existence(read.symbol, point) {
            FactView::Domain(DomainFact::Existence(Existence::Bound(_))) => true,
            // The run states a fact at each use the statement records. Without
            // one it says nothing of a statement it reached.
            FactView::Pending => fu.ssa.blocks.get(&block).is_none_or(|data| {
                data.statements
                    .get(index)
                    .is_none_or(|statement| statement.uses.contains_key(&read.symbol))
            }),
            _ => false,
        })
    }

    fn may_be_supplied(
        fu: &tcl_unit::api::FunctionUnit,
        ctx: &ReadBeforeSetCtx<'_>,
        read: Option<tcl_lowering::ssa::SsaReadReference>,
        name: &str,
        block: tcl_binding::command_binding::cfg::BlockId,
        index: usize,
    ) -> bool {
        Self::read_is_proven_bound(fu, ctx, read, block, index)
            || Self::unseen_may_supply(fu, ctx, read, name, block, index)
    }

    /// Whether code out of sight ran first and may have made what is read.
    fn unseen_may_supply(
        fu: &tcl_unit::api::FunctionUnit,
        ctx: &ReadBeforeSetCtx<'_>,
        read: Option<tcl_lowering::ssa::SsaReadReference>,
        name: &str,
        block: tcl_binding::command_binding::cfg::BlockId,
        index: usize,
    ) -> bool {
        let element = tcl_syntax::naming::split_element_ref(name).is_some();
        let entry = || {
            read.and_then(|read| Some((fu.ssa.cell_key(read.symbol)?.clone(), read.version?)))
                .is_none_or(|key| ctx.supp.rests_on_entry(&key, &fu.ssa))
        };
        (element || entry())
            && ctx.supp.unseen_call_before(
                &fu.ssa,
                block,
                i32::try_from(index).unwrap_or(-1),
                element,
            )
    }

    /// The variable accesses of the statement at `index`, less the local ones
    /// of a procedure it calls: that procedure's own analysis answers for them.
    pub(super) fn own_accesses<'t>(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        block: tcl_binding::command_binding::cfg::BlockId,
        index: usize,
        tokens: &'t tcl_binding::command_binding::ir::CommandTokens,
    ) -> Vec<&'t tcl_binding::command_binding::SourceVariableAccess> {
        use tcl_binding::command_binding::cfg::Terminator;
        let registry = self.profile_registry();
        let statement = fu.cfg.blocks.get(&block).and_then(|data| {
            data.statements.get(index).map_or_else(
                || data.terminator.as_ref().and_then(Terminator::span),
                |statement| Some(statement.span()),
            )
        });
        let caller = statement.map(|span| fu.abs_span(span));
        let in_called_body = |read: u32| {
            caller.is_some_and(|caller| {
                !(caller.start()..caller.end()).contains(&read)
                    && self.result.all_procs.values().any(|procedure| {
                        let body = procedure.body_span.start()..procedure.body_span.end();
                        body.contains(&read) && !body.contains(&caller.start())
                    })
            })
        };
        tokens
            .facts
            .variable_accesses
            .iter()
            .filter(|access| {
                !in_called_body(fu.abs_span(access.source.span).start())
                    || super::super::helpers::original_read_cell(access, registry.facts())
                        .is_some_and(|cell| cell.namespace_membership_for_advice().is_some())
            })
            .collect()
    }

    /// Whether the text sets a name whose value says nothing of it: one a
    /// command kept as text stores, or none.
    fn text_supplies(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        ir_proc: Option<&tcl_binding::command_binding::ir::Procedure>,
        ctx: &ReadBeforeSetCtx<'_>,
        value: Option<(tcl_lowering::ssa::Symbol, tcl_lowering::ssa::Version)>,
        (name, span): (&str, tcl_lexer::Span),
    ) -> bool {
        (value.is_none_or(|(_, version)| version == 0) || counted_on(fu, ctx, value))
            && self.text_sets(fu, ir_proc, ctx, name, span)
    }

    /// Potential missing contents require closed original read alternatives,
    /// independently of SSA versions. Unknown worlds and existing array roots
    /// cannot donate an undef finding.
    pub(super) fn definite_missing_read_spans(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        ir_proc: Option<&tcl_binding::command_binding::ir::Procedure>,
        ctx: &ReadBeforeSetCtx<'_>,
        exists_guards: &[super::super::helpers::ExistenceGuard],
    ) -> std::collections::HashMap<String, tcl_lexer::Span> {
        let mut missing = std::collections::HashMap::new();
        let registry = self.profile_registry();
        let facts = registry.facts();
        let grammar = self.lexer_config().braced_var;
        let condition_writes = self.condition_writes(fu);
        let computed_writes = fu.authored_name_writes(facts);
        let captures = !super::super::helpers::unconstrained_lifecycles(&fu.cfg).is_empty();
        let executable = fu.diagnostic_value_facts().executable_blocks();
        for (&block, data) in &fu.ssa.blocks {
            if !executable.contains(&block) {
                continue;
            }
            for index in (0..data.statements.len()).chain(std::iter::once(usize::MAX)) {
                let view = tcl_lowering::ssa::SsaSourceView::at_statement(&fu.ssa, block, index);
                let Some(tokens) = view.source_tokens() else {
                    continue;
                };
                for access in self.own_accesses(fu, block, index, tokens) {
                    let Some(presence) = view
                        .read_contents_presence_alternatives_at(
                            &access.source,
                            &access.original_spelling,
                            facts,
                        )
                        .filter(|presence| presence.may_be_undefined())
                    else {
                        continue;
                    };
                    let read_cell = super::super::helpers::original_read_cell(access, facts);
                    if read_is_array_or_guarded(
                        fu,
                        (block, index),
                        access,
                        read_cell.as_ref(),
                        facts,
                    ) {
                        continue;
                    }
                    let read_reference =
                        view.read_reference(&access.source, &access.original_spelling);
                    let value = value_read(fu, read_reference, read_cell.as_ref(), (block, index));
                    let killed = value.is_some_and(|(symbol, version)| {
                        is_killed(fu, ctx, symbol, version)
                            || unset_or_missing(fu, ctx, symbol, version)
                    });
                    let name = var_reference_for_style(&access.original_spelling, grammar);
                    let name = name.to_owned();
                    if !killed
                        && (Self::may_be_supplied(fu, ctx, read_reference, &name, block, index)
                            || read_reference.is_some_and(|read| {
                                written_on_success(fu, read, (block, index), facts)
                            })
                            || value.is_some_and(|value| {
                                presence.may_be_defined() && self.is_a_loop_variable(fu, value)
                                    || set_by_its_loop(fu, ctx, value, block)
                            })
                            || computed_writes.may_precede(
                                &fu.cfg,
                                block,
                                access.source.span.start(),
                            ))
                    {
                        continue;
                    }
                    if ctx.supp.suppresses(&name)
                        || is_guarded(
                            fu,
                            exists_guards,
                            read_cell.as_ref(),
                            block,
                            (value, killed),
                        )
                        || condition_writes.covers(&name, &fu.ssa, block, presence.may_be_defined())
                        || self.original_read_startup_readable(
                            access,
                            read_cell.as_ref(),
                            read_reference,
                            killed,
                            ctx,
                        )
                        || !killed && is_known_defined(ctx, read_cell.as_ref(), &name)
                    {
                        continue;
                    }
                    let span = fu.abs_span(access.source.span);
                    let once = !killed && presence.may_be_defined();
                    if once
                        && (captures && counted_on(fu, ctx, value)
                            || self.text_supplies(fu, ir_proc, ctx, value, (&name, span))
                            || self.missing_only_when_repeated(fu, ctx, &name, span))
                        || ctx.constrained.may_bind(self, ctx.frame(), &name, span)
                    {
                        continue;
                    }
                    rbs_trace_read("physical_candidate", &name, span);
                    note_earliest(&mut missing, name, span);
                }
            }
        }
        missing
    }
}

/// Whether the value `read` takes is what a command stores only if it
/// succeeds, as `regexp` and `string is -failindex` do. Its result, which may
/// be tested apart from the read, says whether it did. A `switch` has no such
/// result, and `-matchvar` is stored for certain only where an arm always runs.
fn written_on_success(
    fu: &tcl_unit::api::FunctionUnit,
    read: tcl_lowering::ssa::SsaReadReference,
    (block, index): (tcl_binding::command_binding::cfg::BlockId, usize),
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    use tcl_binding::command_binding::ir::Statement;
    let Some(version) = version_read(fu, read, (block, index)) else {
        return false;
    };
    let writer = fu.ssa.blocks.iter().find_map(|(block, data)| {
        let index = data
            .statements
            .iter()
            .position(|statement| statement.defs.get(&read.symbol) == Some(&version))?;
        fu.cfg.blocks.get(block)?.statements.get(index)
    });
    let Some(Statement::Call { command, args, .. } | Statement::Barrier { command, args, .. }) =
        writer
    else {
        return false;
    };
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    super::spelled_reads::always_runs_an_arm(command, &args, registry).unwrap_or_else(|| {
        registry
            .invocation_traits(command, &args, registry.own_surface_query())
            .contains(tcl_registry::Traits::CONDITIONAL_VARIABLE_WRITE)
    })
}

pub(super) fn is_killed(
    fu: &tcl_unit::api::FunctionUnit,
    ctx: &ReadBeforeSetCtx<'_>,
    symbol: tcl_lowering::ssa::Symbol,
    version: tcl_lowering::ssa::Version,
) -> bool {
    fu.ssa
        .cell_key(symbol)
        .is_some_and(|cell| ctx.supp.killed.contains(&(cell.clone(), version)))
}

/// Whether `version` is what `catch {unset name}` leaves: the variable is gone
/// where the `unset` succeeds, and was missing already where it fails.
fn unset_or_missing(
    fu: &tcl_unit::api::FunctionUnit,
    ctx: &ReadBeforeSetCtx<'_>,
    symbol: tcl_lowering::ssa::Symbol,
    version: tcl_lowering::ssa::Version,
) -> bool {
    use tcl_binding::command_binding::cfg::Terminator;
    let Some((merge, phi)) = fu.ssa.blocks.iter().find_map(|(&block, data)| {
        let phi = data
            .phis
            .iter()
            .find(|phi| phi.name == symbol && phi.version == version)?;
        Some((block, phi))
    }) else {
        return false;
    };
    let mut unset = false;
    phi.incoming.iter().all(|(&from, &incoming)| {
        if is_killed(fu, ctx, symbol, incoming) {
            unset = true;
            return true;
        }
        let Some(Terminator::Goto { target: body, .. }) = fu
            .cfg
            .blocks
            .get(&from)
            .and_then(|data| data.terminator.as_ref())
        else {
            return false;
        };
        *body != merge
            && fu
                .ssa
                .blocks
                .get(body)
                .and_then(|data| data.statements.first())
                .is_some_and(|first| {
                    first.defs.len() == 1
                        && first.uses.get(&symbol) == Some(&incoming)
                        && first
                            .defs
                            .get(&symbol)
                            .is_some_and(|&left| is_killed(fu, ctx, symbol, left))
                })
    }) && unset
}

/// What a read takes: the version the reference records, or the one in force
/// ahead of it.
fn value_read(
    fu: &tcl_unit::api::FunctionUnit,
    reference: Option<tcl_lowering::ssa::SsaReadReference>,
    cell: Option<&tcl_names::variable::VariableCellKey>,
    point: (tcl_binding::command_binding::cfg::BlockId, usize),
) -> Option<(tcl_lowering::ssa::Symbol, tcl_lowering::ssa::Version)> {
    let symbol = match reference {
        Some(read) => read.symbol,
        None => fu.ssa.cell_symbol(cell?)?,
    };
    let version = reference
        .and_then(|read| version_read(fu, read, point))
        .or_else(|| version_ahead(fu, symbol, point))?;
    Some((symbol, version))
}

/// Whether a later read counts on the value a captured script binds.
fn counted_on(
    fu: &tcl_unit::api::FunctionUnit,
    ctx: &ReadBeforeSetCtx<'_>,
    value: Option<(tcl_lowering::ssa::Symbol, tcl_lowering::ssa::Version)>,
) -> bool {
    value.is_some_and(|(symbol, version)| {
        fu.ssa
            .cell_key(symbol)
            .is_some_and(|cell| !ctx.supp.can_undef.contains(&(cell.clone(), version)))
    })
}

/// The version in force ahead of the statement at `index` of `block`.
fn version_ahead(
    fu: &tcl_unit::api::FunctionUnit,
    symbol: tcl_lowering::ssa::Symbol,
    (block, index): (tcl_binding::command_binding::cfg::BlockId, usize),
) -> Option<tcl_lowering::ssa::Version> {
    let data = fu.ssa.blocks.get(&block)?;
    if index == usize::MAX {
        return data.exit_versions.get(&symbol).copied();
    }
    let ahead = data.statements.get(..index)?;
    ahead
        .iter()
        .rev()
        .find_map(|statement| statement.defs.get(&symbol).copied())
        .or_else(|| data.entry_versions.get(&symbol).copied())
}

/// Whether a loop ahead of `block` sets what it reads each time round. The loop
/// is taken to run.
fn set_by_its_loop(
    fu: &tcl_unit::api::FunctionUnit,
    ctx: &ReadBeforeSetCtx<'_>,
    (symbol, version): (tcl_lowering::ssa::Symbol, tcl_lowering::ssa::Version),
    block: tcl_binding::command_binding::cfg::BlockId,
) -> bool {
    let version = fu.ssa.binding_version(symbol, version);
    fu.ssa.cell_key(symbol).is_some_and(|cell| {
        ctx.supp
            .after_loop_defined(&(cell.clone(), version), fu.cfg.block_name(block))
    })
}

/// Whether the value facts show a loop that is reached and never entered.
pub(super) fn passes_a_loop_by(fu: &tcl_unit::api::FunctionUnit) -> bool {
    let runs = fu.diagnostic_value_facts().executable_blocks();
    let every: std::collections::HashSet<_> = fu.cfg.blocks.keys().copied().collect();
    let forest = tcl_lowering::loops::build_loop_forest(&fu.cfg, &fu.ssa, &every);
    forest.loops.iter().any(|natural| {
        let reached = |name: &str| fu.cfg.block_id(name).is_some_and(|id| runs.contains(&id));
        let mut body = natural
            .blocks
            .iter()
            .filter(|name| **name != natural.header);
        reached(&natural.header) && natural.blocks.len() > 1 && !body.any(|name| reached(name))
    })
}

/// The version `read` takes, or the one its statement uses where the reference
/// records none.
fn version_read(
    fu: &tcl_unit::api::FunctionUnit,
    read: tcl_lowering::ssa::SsaReadReference,
    (block, index): (tcl_binding::command_binding::cfg::BlockId, usize),
) -> Option<tcl_lowering::ssa::Version> {
    read.version.or_else(|| {
        let reader = fu.ssa.blocks.get(&block)?.statements.get(index)?;
        reader.uses.get(&read.symbol).copied()
    })
}

/// Reading a live array as a scalar is a wrong-kind error, rather than evidence
/// that the root cell is undefined, and a guard in the read's own condition
/// answers for it.
fn read_is_array_or_guarded(
    fu: &tcl_unit::api::FunctionUnit,
    point: (tcl_binding::command_binding::cfg::BlockId, usize),
    access: &tcl_binding::command_binding::SourceVariableAccess,
    cell: Option<&tcl_names::variable::VariableCellKey>,
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    use super::super::helpers::{
        original_condition_read_is_guarded, original_read_is_live_array_scalar,
    };
    original_read_is_live_array_scalar(access, registry)
        || cell.is_some_and(|cell| {
            let span = fu.abs_span(access.source.span);
            original_condition_read_is_guarded(fu, point, span, cell, registry)
        })
}

/// Records the read of `name` at `span`, unless `reads` has an earlier one.
pub(super) fn note_earliest(
    reads: &mut std::collections::HashMap<String, tcl_lexer::Span>,
    name: String,
    span: tcl_lexer::Span,
) {
    let earliest = reads.entry(name).or_insert(span);
    *earliest = earlier_span(*earliest, span);
}

pub(super) const fn earlier_span(old: tcl_lexer::Span, new: tcl_lexer::Span) -> tcl_lexer::Span {
    if new.start() < old.start() { new } else { old }
}

/// Whether an existence check guards the read of `cell`, or of `value` where
/// the lookup leaves the cell open, in `block`. A value that is `gone`
/// needs a check after its `unset`, where the same version is in force.
fn is_guarded(
    fu: &tcl_unit::api::FunctionUnit,
    guards: &[super::super::helpers::ExistenceGuard],
    cell: Option<&tcl_names::variable::VariableCellKey>,
    block: tcl_binding::command_binding::cfg::BlockId,
    (value, gone): (
        Option<(tcl_lowering::ssa::Symbol, tcl_lowering::ssa::Version)>,
        bool,
    ),
) -> bool {
    let cell = cell.or_else(|| fu.ssa.cell_key(value?.0));
    guards.iter().any(|(guarded, dominator)| {
        Some(guarded) == cell
            && block_dominated_by(&fu.ssa, block, *dominator)
            && value.filter(|_| gone).is_none_or(|(symbol, version)| {
                let entry = fu.ssa.blocks.get(dominator);
                entry.and_then(|data| data.entry_versions.get(&symbol)) == Some(&version)
            })
    })
}

fn is_known_defined(
    ctx: &ReadBeforeSetCtx<'_>,
    cell: Option<&tcl_names::variable::VariableCellKey>,
    name: &str,
) -> bool {
    cell.is_some_and(|cell| ctx.cell_facts.known_defined.contains(cell))
        || ctx.extra_known_defined.contains(name)
}
