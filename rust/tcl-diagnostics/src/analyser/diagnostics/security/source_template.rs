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

//! Template diagnostics over selected original source and independent SSA values.

use super::w102_diagnostic;
use crate::analyser::diagnostic_registry::OriginalDiagnosticInvocation;
use crate::analyser::state::Analyser;
use tcl_binding::command_binding::ModuleInvocationSource;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_core_types::DiagCode;

impl Analyser {
    /// W102 uses the same selected-schema Structure plan as materialized
    /// source footprints. Original lexical substitutions and captured operand
    /// coordinates remain independent of any actual template value/evaluation.
    pub(in crate::analyser) fn emit_w102_subst_injection(
        &mut self,
        original: Option<&OriginalDiagnosticInvocation>,
    ) {
        let Some(original) = original else { return };
        let Some(input) = self.result.resolved_input.as_ref() else {
            return;
        };
        if !original.matches_analysis(&self.result, &self.source) {
            return;
        }
        let registry = original.context().commands();
        let Some(metadata) =
            tcl_binding::registry_invocation::InvocationMetadataContext::for_analysis_input(
                registry.facts(),
                input,
            )
        else {
            return;
        };
        let Some((performed, index)) = original
            .with_schema(|schema| {
                let performed = schema.substitutions_performed()?;
                let index = tcl_binding::command_binding::source_word_plans::source_template_plan(
                    schema,
                    registry.facts(),
                    metadata,
                    original.head().config(),
                )
                .map_or_else(
                    || schema.words.arguments().exact_argv_len()?.checked_sub(1),
                    |plan| Some(plan.operand.0),
                )?;
                Some((performed, index))
            })
            .flatten()
        else {
            return;
        };
        let Some(word) = original.word(index) else {
            return;
        };
        if !super::super::usage::original_word_has_substitution(word)
            || (!performed.commands && !performed.variables)
        {
            return;
        }
        let Some(subject) = original.subject(
            crate::analyser::RegistrySourceDiagnosticKind::TemplateSubstitution,
            Some(index),
        ) else {
            return;
        };
        let advice = substitution_narrowing_switches(original, performed);
        self.result.diagnostics.push(
            w102_diagnostic(original.command(), word.span(), performed, advice)
                .with_subject(subject),
        );
    }

    /// Refine W102 only after the actual CU, function, original token vector
    /// and selected effective template operand agree. A missing/stale record
    /// cannot remove an existing source finding or resurrect a replacement.
    pub(in crate::analyser) fn emit_w102_template_plans(
        &mut self,
        cu: &tcl_compiler::compilation_unit::CompilationUnit,
    ) {
        let generation = self.analysis_context();
        let registry = generation.commands();
        let module = &cu.ir_module;
        if module.source.bytes() != self.source.as_bytes()
            || !module
                .facts
                .retained_source_bindings
                .as_ref()
                .is_some_and(|owner| owner.matches_module(module, registry.facts()))
        {
            return;
        }
        for unit in std::iter::once(&cu.top_level)
            .chain(cu.procedures.values())
            .chain(cu.methods.values())
            .chain(cu.body_lowering_functions().map(|(_, function)| function))
        {
            let Some(metadata) =
                unit.invocation_metadata_context_for_module(registry.facts(), module)
            else {
                continue;
            };
            let Some(purpose) =
                module.original_invocation_source_purpose(registry.facts(), metadata)
            else {
                continue;
            };
            let records =
                if purpose == tcl_binding::native::OriginalInvocationSourcePurpose::Logical {
                    let Some(values) =
                        tcl_compiler::value_queries::OriginalDiagnosticValues::for_module_function(
                            module,
                            unit,
                            registry.facts(),
                        )
                    else {
                        continue;
                    };
                    values.template_plans()
                } else {
                    // Diagnostic knowledge: the semantic producer when the
                    // unit owns one, else the executable result.
                    unit.diagnostic_value_facts()
                        .template_plans()
                        .iter()
                        .collect()
                };
            for record in records {
                let Some(segment) = original_template_segment(unit, record) else {
                    continue;
                };
                let head = segment.argv[0];
                let arguments = segment.arg_tokens();
                let Some(original) = self.original_diagnostic_call_at(head, arguments) else {
                    continue;
                };
                let mut original_record = record.clone();
                original_record.span = unit.abs_span(record.span);
                self.refine_original_template_record(&original_record, &original);
            }
        }
    }
    fn refine_original_template_record(
        &mut self,
        record: &tcl_analysis::sccp::TemplatePlanRecord,
        original: &OriginalDiagnosticInvocation,
    ) {
        let index = record.plan.operand.0;
        let Some(word) = original.word(index) else {
            return;
        };
        if word.span() != record.span
            && word
                .tokens()
                .first()
                .is_none_or(|token| token.span != record.span)
        {
            return;
        }
        let Some(performed) = original
            .with_schema(
                tcl_binding::registry_invocation::source_schema_queries::substitutions_performed,
            )
            .flatten()
        else {
            return;
        };
        let Some(projected) = original_template_switch_values(original, record) else {
            return;
        };
        let Some(selected) = projected
            .with_schema(
                tcl_binding::registry_invocation::source_schema_queries::substitutions_performed,
            )
            .flatten()
        else {
            return;
        };
        // The settled plan remains a separate value premise; selected
        // source effects validate its effective operand/switch shape.
        if selected != record.plan.kinds && record.switches.is_some() {
            return;
        }
        if record.switches.is_none() && performed != record.plan.kinds {
            return;
        }
        let Some(subject) = projected.subject(
            crate::analyser::RegistrySourceDiagnosticKind::TemplateSubstitution,
            Some(index),
        ) else {
            return;
        };
        self.result.diagnostics.retain(|diagnostic| {
            !(diagnostic.code == DiagCode::W102
                && diagnostic.subject().is_some_and(|subject| match subject {
                    crate::analyser::DiagnosticSubject::RegistrySource(subject) => {
                        subject.kind()
                            == crate::analyser::RegistrySourceDiagnosticKind::TemplateSubstitution
                            && subject.words() == original.words()
                            && subject.argument() == Some(index)
                    }
                    _ => false,
                }))
        });
        if record.plan.dynamic && (selected.commands || selected.variables) {
            let advice = substitution_narrowing_switches(&projected, selected);
            self.result.diagnostics.push(
                w102_diagnostic(projected.command(), word.span(), selected, advice)
                    .with_subject(subject),
            );
        }
    }
}

/// Advisory option proposals use the original selected vocabulary and
/// captured prefix. Proposed words do not acquire original argv authority.
fn substitution_narrowing_switches(
    original: &OriginalDiagnosticInvocation,
    performed: tcl_registry::substitution::SubstitutionKinds,
) -> Option<Vec<&'static str>> {
    original.with_schema(|schema| {
        let arguments = schema.words.arguments();
        let count = arguments.exact_argv_len()?;
        let (operand, switches) = (0..count)
            .map(|index| arguments.literal_at(index))
            .collect::<Vec<_>>()
            .split_last()
            .map(|(operand, switches)| (*operand, switches.to_vec()))?;
        let switches = switches.into_iter().collect::<Option<Vec<_>>>()?;
        let operand = operand.unwrap_or_default();
        if !schema.option_effects().complete {
            return None;
        }
        let mut chosen: Vec<&'static str> = Vec::new();
        let mut current = performed;
        for option in schema.semantics.options.available() {
            if !current.commands && !current.variables {
                break;
            }
            let mut trial = switches.clone();
            trial.extend(chosen.iter().copied());
            trial.push(option.name);
            trial.push(operand);
            let kinds = schema.authored_source_substitution_proposal(
                tcl_registry::InvocationArguments::literals(&trial),
            );
            let Some(kinds) = kinds else { continue };
            let narrows =
                (current.commands && !kinds.commands) || (current.variables && !kinds.variables);
            let widens = (!current.commands && kinds.commands)
                || (!current.variables && kinds.variables)
                || kinds.backslashes != current.backslashes;
            if narrows && !widens {
                chosen.push(option.name);
                current = kinds;
            }
        }
        (!current.commands && !current.variables).then_some(chosen)
    })?
}

/// A settled record must retain one unanimous original vector at the same
/// template word. Labels, cooked strings and offsets alone cannot select it.
fn original_template_segment(
    unit: &tcl_compiler::compilation_unit::FunctionUnit,
    record: &tcl_analysis::sccp::TemplatePlanRecord,
) -> Option<tcl_source::segment::SegmentedCommand> {
    let statements = unit
        .cfg
        .command_binding_sites
        .iter()
        .filter_map(|site| site.source_tokens.as_deref())
        .chain(
            unit.cfg
                .blocks
                .values()
                .flat_map(|block| block.statements.iter())
                .filter_map(tcl_binding::command_binding::ir::Statement::tokens),
        )
        .filter(|tokens| tokens.synthetic.is_none());
    let holds = |tokens: &tcl_binding::command_binding::ir::CommandTokens| {
        tokens.argv.iter().skip(1).any(|span| *span == record.span)
    };
    let mut sites = statements.clone().filter(|tokens| holds(tokens)).cloned();
    // A plan for a call a word substitutes (#2451) names that call's words.
    let nested = statements.flat_map(|tokens| {
        tcl_binding::native::checked_lifted_calls(tokens, unit.source_lexer_config().nested())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|call| call.tokens)
            .filter(|tokens| holds(tokens))
    });
    let tokens = if let Some(first) = sites.next() {
        only(sites, first)?
    } else {
        let mut nested = nested;
        let first = nested.next()?;
        only(nested, first)?
    };
    let tokens = &tokens;
    let binding = tokens.source_binding()?;
    binding.original_lexer_config_for_tokens(tokens)?;
    let (segment, recorded) = binding.original_recorded_command()?;
    (recorded.words() == tokens.words() && recorded.argv == tokens.argv).then_some(segment)
}

/// Settled switches supplement genuine ordinary written operands. Captures
/// retain their original literal value and ordinal; disagreement refuses.
fn original_template_switch_values(
    original: &OriginalDiagnosticInvocation,
    record: &tcl_analysis::sccp::TemplatePlanRecord,
) -> Option<OriginalDiagnosticInvocation> {
    let Some(switches) = &record.switches else {
        return Some(original.clone());
    };
    if switches.len() != record.plan.operand.0 {
        return None;
    }
    let mut literals = Vec::new();
    for (ordinal, value) in switches.iter().enumerate() {
        if let Some(current) = original.literal(ordinal) {
            if current != value {
                return None;
            }
        } else {
            literals.push((original.written_index(ordinal)?, value.clone()));
        }
    }
    original.with_supplemental_literals(&literals)
}

/// `first` when every remaining item equals it.
fn only<T: PartialEq>(mut items: impl Iterator<Item = T>, first: T) -> Option<T> {
    items.all(|other| other == first).then_some(first)
}
