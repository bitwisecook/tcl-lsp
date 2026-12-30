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

//! Conditional warnings retain source metadata independently of execution.

use super::{TaintColour, TaintLattice, TaintSourceContext, TaintWarning};
use crate::compilation_unit::FunctionUnit;
use std::collections::HashMap;
use tcl_binding::command_binding::ir::CommandBindingSites;
use tcl_binding::command_binding::ir::CommandTokens;
use tcl_binding::command_binding::ir::Module;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::registry_invocation::{EffectiveCommandWords, EffectiveInvocationWord};
use tcl_lowering::ssa::{SsaSourceView, ValueKey};
use tcl_registry::facts::FactView;
use tcl_registry::resolved_invocation::AuthoredSourceDestructivePathArguments;
use tcl_source::words::SourceSite;
use tcl_source::words::WordExpr;
use tcl_source::words::WordPart;

struct SourceWarningInvocation {
    command: String,
    effective: EffectiveCommandWords,
    constraints: Vec<tcl_registry::taint::SetterConstraint>,
    paths: Option<AuthoredSourceDestructivePathArguments>,
    config: tcl_lexer::LexerConfig,
}

fn source_warning_invocation(
    registry: FactView<'_>,
    module: &Module,
    tokens: &CommandTokens,
) -> Option<SourceWarningInvocation> {
    let binding = tokens.source_binding()?;
    let metadata = binding.original_invocation_metadata_for_module(tokens, module, registry)?;
    metadata.source_analysis_input()?;
    let config = binding.original_lexer_config_for_tokens(tokens)?;
    let schema = |selected: &tcl_registry::ResolvedInvocation<'_, '_>| {
        Some((
            selected
                .authored_source_descriptors()
                .command
                .setter_constraints
                .to_vec(),
            selected.authored_source_destructive_path_arguments(),
        ))
    };
    if let Some(assistance) =
        tcl_binding::registry_invocation::original_registry_invocation_assistance_with_metadata_context(
            registry,
            Some(metadata),
            tokens,
        )
        && assistance.unanimous_command_words().is_some()
        && let Some(shape) = assistance.candidates.first()
        && let Some((constraints, paths)) =
            shape.with_source_schema(registry, metadata, tokens, schema)
    {
        return Some(SourceWarningInvocation {
            command: shape.command.clone(),
            effective: shape.effective.clone(),
            constraints,
            paths,
            config,
        });
    }
    // Hosted names retain their own original vector, rather than borrowing a
    // Native handler or a Logical candidate from the written command label.
    let hosted =
        tcl_binding::registry_invocation::hosted_source_taint_invocation(registry, tokens)?;
    let shape = hosted.metadata.shape();
    let (constraints, paths) = shape.with_source_schema(registry, metadata, schema)?;
    Some(SourceWarningInvocation {
        command: shape.command().to_owned(),
        effective: hosted.effective,
        constraints,
        paths,
        config,
    })
}

impl SourceWarningInvocation {
    fn span(
        &self,
        tokens: &CommandTokens,
        argument: usize,
        fallback: tcl_lexer::Span,
    ) -> tcl_lexer::Span {
        self.effective
            .written_argument(argument)
            .and_then(|written| tokens.argv.get(written + 1).copied())
            .unwrap_or(fallback)
    }

    fn literal(&self, word: &WordExpr) -> EffectiveInvocationWord {
        tcl_binding::registry_invocation::effective_invocation_word(
            word,
            self.config.escapes,
            tcl_syntax::word_rules::WordValueRules::from_config(&self.config),
        )
    }

    fn variable(&self, spelling: &str) -> String {
        tcl_syntax::naming::var_reference_for_style(spelling, self.config.braced_var).to_owned()
    }
}

fn original_tokens<'a>(
    function: &'a FunctionUnit,
    view: SsaSourceView<'a>,
    statement: &'a tcl_binding::command_binding::ir::Statement,
) -> Option<&'a CommandTokens> {
    let retained = CommandBindingSites::unanimous_statement_source_tokens(
        function.cfg.command_binding_sites.at_span(statement.span()),
        statement,
    )?;
    if view.source_tokens().is_some_and(|point| point != retained) {
        return None;
    }
    Some(retained)
}

fn variable_reads(word: &WordExpr) -> Vec<(&str, &SourceSite)> {
    match word {
        WordExpr::Variable { spelling, source } => vec![(spelling, source)],
        WordExpr::Template { parts, .. } => parts
            .iter()
            .filter_map(|part| match part {
                WordPart::Variable { spelling, source } => Some((spelling.as_str(), source)),
                WordPart::Text { .. }
                | WordPart::CommandSubstitution { .. }
                | WordPart::Opaque { .. } => None,
            })
            .collect(),
        WordExpr::Literal { .. }
        | WordExpr::BracedLiteral { .. }
        | WordExpr::CommandSubstitution { .. }
        | WordExpr::Expand { .. }
        | WordExpr::Opaque { .. } => Vec::new(),
    }
}

fn read_taint<S: std::hash::BuildHasher>(
    view: SsaSourceView<'_>,
    source: &SourceSite,
    spelling: &str,
    taints: &HashMap<ValueKey, TaintLattice, S>,
) -> Option<TaintLattice> {
    let read = view.read_reference(source, spelling)?;
    taints.get(&(read.symbol, read.version?)).copied()
}

/// Path-concatenation advice with the same Module/FU currency and full lexer.
/// Source reachability is diagnostic knowledge, not Native execution authority.
#[must_use]
pub fn find_path_concat_warnings_for_module_function<S: std::hash::BuildHasher>(
    function: &FunctionUnit,
    module: &Module,
    registry: FactView<'_>,
    taints: &HashMap<ValueKey, TaintLattice, S>,
) -> Vec<crate::path_concat::PathConcatWarning> {
    if TaintSourceContext::for_module_function(registry, module, function)
        .metadata
        .is_none()
    {
        return Vec::new();
    }
    crate::path_concat::find_path_concat_warnings(
        &function.cfg,
        &function.ssa,
        &function.rendered_props,
        taints,
        function.diagnostic_value_facts().executable_blocks(),
        function.source_lexer_config(),
    )
}

/// Setter warnings from the owning Module/FU, original argv and diagnostic values.
/// Missing ownership is terminal. Conditional knowledge supplies no Native
/// setter, completed read, sanitisation or executable replacement permission.
#[must_use]
pub fn find_setter_constraint_warnings_for_module_function<S: std::hash::BuildHasher>(
    function: &FunctionUnit,
    module: &Module,
    registry: FactView<'_>,
    taints: &HashMap<ValueKey, TaintLattice, S>,
) -> Vec<TaintWarning> {
    let source = TaintSourceContext::for_module_function(registry, module, function);
    if source.metadata.is_none() || !super::is_irules_dialect(source.dialect) {
        return Vec::new();
    }
    let values = function.diagnostic_value_facts();
    let mut warnings = Vec::new();
    let safe_colours =
        TaintColour::PATH_PREFIXED | TaintColour::PATH_NORMALISED | TaintColour::PATH_BOUNDED;
    for block in super::cfg_order(&function.cfg) {
        if !values.executable_blocks().contains(&block) {
            continue;
        }
        let Some(statements) = function.ssa.blocks.get(&block) else {
            continue;
        };
        for (index, statement) in statements.statements.iter().enumerate() {
            let view = SsaSourceView::at_statement(&function.ssa, block, index);
            let Some(tokens) = original_tokens(function, view, &statement.statement) else {
                continue;
            };
            let Some(selected) = source_warning_invocation(registry, module, tokens) else {
                continue;
            };
            for constraint in &selected.constraints {
                let argument = usize::from(constraint.arg_index);
                let Some(word) = selected.effective.words.get(argument + 1) else {
                    continue;
                };
                let mut variable = String::new();
                let prefix_known = match selected.literal(word) {
                    EffectiveInvocationWord::Literal(value) => {
                        Some(value.starts_with(constraint.required_prefix))
                    }
                    EffectiveInvocationWord::ByteLiteral(value) => {
                        Some(value.starts_with(constraint.required_prefix.as_bytes()))
                    }
                    _ => None,
                };
                let violates = if let Some(prefix_known) = prefix_known {
                    !prefix_known
                } else if let Some((spelling, read_source)) = word.sole_variable_substitution() {
                    variable = selected.variable(spelling);
                    let known = view
                        .read_occurrence_reference(read_source, spelling)
                        .and_then(|key| values.values().get(&key))
                        .and_then(|value| match value {
                            tcl_values::lattice::LatticeValue::Const(value) => {
                                tcl_analysis::value_transfer::const_text(value)
                            }
                            _ => None,
                        });
                    if let Some(value) = known {
                        !value.starts_with(constraint.required_prefix)
                    } else {
                        !read_taint(view, read_source, spelling, taints).is_some_and(|taint| {
                            taint.is_tainted() && taint.colours.intersects(safe_colours)
                        })
                    }
                } else {
                    true
                };
                if violates {
                    warnings.push(TaintWarning {
                        source_sink: None,
                        span: selected.span(tokens, argument, statement.statement.span()),
                        variable,
                        sink_command: selected.command.clone(),
                        code: constraint.code,
                        message: constraint.message.to_owned(),
                        replacement: None,
                        fixes: Vec::new(),
                    });
                }
            }
        }
    }
    warnings
}

/// Destructive-path warnings from the original source schema and exact read sites.
/// Only represented colours suppress. Written guard/normalise labels cannot
/// establish path safety; dynamic option selection remains MAY metadata.
#[must_use]
pub fn find_destructive_file_warnings_for_module_function<S: std::hash::BuildHasher>(
    function: &FunctionUnit,
    module: &Module,
    registry: FactView<'_>,
    taints: &HashMap<ValueKey, TaintLattice, S>,
) -> Vec<TaintWarning> {
    if TaintSourceContext::for_module_function(registry, module, function)
        .metadata
        .is_none()
    {
        return Vec::new();
    }
    let values = function.diagnostic_value_facts();
    let mut warnings = Vec::new();
    for block in super::cfg_order(&function.cfg) {
        if !values.executable_blocks().contains(&block) {
            continue;
        }
        let Some(statements) = function.ssa.blocks.get(&block) else {
            continue;
        };
        for (index, statement) in statements.statements.iter().enumerate() {
            let view = SsaSourceView::at_statement(&function.ssa, block, index);
            let Some(tokens) = original_tokens(function, view, &statement.statement) else {
                continue;
            };
            let Some(selected) = source_warning_invocation(registry, module, tokens) else {
                continue;
            };
            let Some(paths) = selected.paths.as_ref() else {
                continue;
            };
            let mut warning = None;
            for argument in paths.arguments.clone() {
                let Some(word) = selected.effective.words.get(argument + 1) else {
                    continue;
                };
                for (spelling, read_source) in variable_reads(word) {
                    let taint = read_taint(view, read_source, spelling, taints);
                    let normalised = taint.is_some_and(|taint| {
                        taint.is_tainted() && taint.colours.contains(TaintColour::PATH_NORMALISED)
                    });
                    let bounded = taint.is_some_and(|taint| {
                        taint.is_tainted() && taint.colours.contains(TaintColour::PATH_BOUNDED)
                    });
                    if bounded && !paths.selection_unknown {
                        continue;
                    }
                    let variable = selected.variable(spelling);
                    let selector = paths.subcommands.join(" ");
                    let sink = if selector.is_empty() {
                        selected.command.clone()
                    } else {
                        format!("{} {selector}", selected.command)
                    };
                    let message = if normalised {
                        format!(
                            "{sink} with normalised path (${variable}) — verify it stays within the intended directory."
                        )
                    } else {
                        format!(
                            "{sink} with a variable path (${variable}) risks path-traversal. Normalise the path and verify it stays within the intended directory."
                        )
                    };
                    warning = Some(TaintWarning {
                        source_sink: None,
                        span: selected.span(tokens, argument, statement.statement.span()),
                        variable,
                        sink_command: sink,
                        code: tcl_core_types::DiagCode::W313,
                        message,
                        replacement: None,
                        fixes: Vec::new(),
                    });
                    break;
                }
                if warning.is_some() {
                    break;
                }
            }
            warnings.extend(warning);
        }
    }
    warnings
}
