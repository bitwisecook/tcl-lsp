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

//! Completion from original effective argv or independent hosted source schema.

use super::{CompletionItem, package_version_floor};
use tcl_compiler::analyser::AnalysisResult;
use tcl_registry::{CommandSpec, Traits};

struct SelectedContext {
    spec: CommandSpec,
    options: Vec<tcl_registry::hover::OptionSpec>,
    arguments: Vec<Option<String>>,
    active: usize,
}

pub(super) fn items(
    source: &str,
    cursor: u32,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    partial: &str,
) -> Option<Vec<CompletionItem>> {
    let current = crate::original_context::CurrentSourceContext::capture(source, analysis)?;
    let selected = select(source, analysis, cursor)?;
    let config = current.config();
    let context = current.context();
    let spec = &selected.spec;
    let profile = analysis.resolved_profile()?;
    let floor = package_version_floor(analysis, spec, profile);
    let query = Some(context.context().authoring_query());
    let first = selected.arguments.first().and_then(Option::as_deref);
    let sub = (selected.active >= 1)
        .then(|| first.and_then(|name| spec.resolve_subcommand_for_dialect(name, query)))
        .flatten();
    let switches = SwitchAdvice {
        analysis,
        config,
        spec,
        context: context.context(),
        floor,
        query,
    };
    if let Some(items) = switches.items(source, line, character, &selected) {
        return Some(items);
    }
    if selected.active == 0 {
        if spec.traits.contains(Traits::IS_EVENT_HANDLER) {
            return Some(super::event_name_completions(partial, analysis));
        }
        if spec.traits.contains(Traits::INVOKES_USER_PROC) {
            return Some(super::invoked_proc_completions(analysis, partial));
        }
        if !spec.subcommands.is_empty() {
            let subs = context
                .context()
                .available_subcommands(spec)
                .into_iter()
                .filter(|sub| sub.available_for_version(floor))
                .collect::<Vec<_>>();
            return Some(super::arg_value_completions_from_subcommands(
                subs, partial, config,
            ));
        }
    }
    if let Some(sub) = sub {
        if selected.active == 1 && !sub.sub_subcommands.is_empty() {
            return Some(super::sub_subcommand_completions(
                context
                    .context()
                    .available_sub_subcommands(spec, sub, floor),
                partial,
                config,
            ));
        }
        if let Some(index) = selected
            .active
            .checked_sub(1)
            .and_then(|index| u8::try_from(index).ok())
        {
            let values = sub.available_arg_values_at(index, floor);
            if !values.is_empty() {
                return Some(super::arg_value_completions_from(values, partial, config));
            }
        }
    }
    if let Some(items) = option_values(&selected, floor, partial, config) {
        return Some(items);
    }
    if spec.traits.contains(Traits::IS_EVENT_HANDLER) {
        // The registry's declaration layout says what this position takes —
        // a clause keyword not yet written, or a value after `timing`.
        let written: Vec<Option<&str>> = selected.arguments.iter().map(Option::as_deref).collect();
        return match current.registry().irules_event_declaration_slot(
            spec,
            &written,
            selected.active,
            floor,
        )? {
            tcl_registry::events::IrulesDeclarationSlot::Clause(values)
            | tcl_registry::events::IrulesDeclarationSlot::Timing(values)
                if !values.is_empty() =>
            {
                Some(super::arg_value_completions_from(values, partial, config))
            }
            _ => None,
        };
    }
    let index = u8::try_from(selected.active).ok()?;
    let values = spec.available_arg_values_at(index, floor);
    (!values.is_empty()).then(|| super::arg_value_completions_from(values, partial, config))
}

struct SwitchAdvice<'a> {
    config: tcl_lexer::LexerConfig,
    analysis: &'a AnalysisResult,
    spec: &'a CommandSpec,
    context: &'a tcl_registry::model::ResolvedContext,
    floor: Option<&'a str>,
    query: Option<tcl_dialect::model::SurfaceQuery<'a>>,
}
impl SwitchAdvice<'_> {
    fn items(
        &self,
        source: &str,
        line: u32,
        character: u32,
        selected: &SelectedContext,
    ) -> Option<Vec<CompletionItem>> {
        let first = selected.arguments.first().and_then(Option::as_deref);
        let sub = (selected.active >= 1)
            .then(|| {
                first.and_then(|name| self.spec.resolve_subcommand_for_dialect(name, self.query))
            })
            .flatten();
        if let Some((switch_partial, edit)) =
            super::switch_partial_at_position(source, line, character, self.analysis)
        {
            let (options, surface) = if let Some(sub) = sub {
                let next = (selected.active >= 2)
                    .then(|| selected.arguments.get(1).and_then(Option::as_deref))
                    .flatten();
                let scope = sub.option_scope(next, self.query, self.floor, self.spec.surface);
                (scope.options, scope.surface)
            } else {
                (self.spec.options, self.spec.surface)
            };
            if !options.is_empty() {
                return Some(super::switch_completions(
                    options,
                    self.context,
                    surface,
                    &switch_partial,
                    edit,
                    self.floor,
                    self.config,
                ));
            }
        }
        None
    }
}

fn option_values(
    selected: &SelectedContext,
    floor: Option<&str>,
    partial: &str,
    config: tcl_lexer::LexerConfig,
) -> Option<Vec<CompletionItem>> {
    let prev = selected
        .arguments
        .get(selected.active.checked_sub(1)?)?
        .as_deref()?;
    if !prev.starts_with('-') {
        return None;
    }
    let option = selected
        .options
        .iter()
        .find(|option| option.matches(prev))?;
    let values = option
        .value_values()
        .iter()
        .filter(|value| value.available_for_version(floor))
        .collect::<Vec<_>>();
    if !values.is_empty() {
        return Some(super::arg_value_completions_from(values, partial, config));
    }
    option
        .value_is_boolean()
        .then(|| super::boolean_value_completions(partial, config))
}

fn select(source: &str, analysis: &AnalysisResult, cursor: u32) -> Option<SelectedContext> {
    let current = crate::original_context::CurrentSourceContext::capture(source, analysis)?;
    if analysis.has_original_vendor_source_names() {
        return select_vendor_context(source, analysis, cursor, &current);
    }
    let commands = crate::original_invocation::registry_commands_in_source(source, analysis)?;
    let (command, words) = commands
        .into_iter()
        .filter(|(command, _)| {
            command.span.start() <= cursor
                && (cursor <= command.span.end()
                    || crate::original_oo::instance_completion::completion_gap(
                        source,
                        command.span.end(),
                        cursor,
                        current.config(),
                    ))
        })
        .min_by_key(|(command, _)| command.span.end().saturating_sub(command.span.start()))?;
    let active = words
        .operands
        .iter()
        .enumerate()
        .find_map(|(index, operand)| {
            let operand = operand.as_ref()?;
            let span = operand
                .word
                .as_ref()
                .map_or(operand.span, tcl_lexer::NativeWord::span);
            (span.start() <= cursor && cursor <= span.end()).then_some(index)
        })
        .or_else(|| {
            crate::original_oo::instance_completion::completion_gap(
                source,
                command.span.end(),
                cursor,
                current.config(),
            )
            .then_some(words.arguments.len())
        })?;
    let arguments = words
        .arguments
        .iter()
        .map(|word| {
            word.literal_bytes()
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
                .map(str::to_owned)
        })
        .collect();
    let (spec, options) = words.with_source_schema(&current.context(), |schema| {
        (
            schema.authored_source_descriptors().command.clone(),
            schema
                .authored_source_available_options()
                .unwrap_or_default()
                .into_iter()
                .cloned()
                .collect(),
        )
    })?;
    Some(SelectedContext {
        spec,
        options,
        arguments,
        active,
    })
}

fn select_vendor_context(
    source: &str,
    analysis: &AnalysisResult,
    cursor: u32,
    current: &crate::original_context::CurrentSourceContext<'_>,
) -> Option<SelectedContext> {
    let (metadata, _) =
        crate::original_invocation::selected_vendor_registry_words_at(source, analysis, cursor)?;
    let shape = metadata.shape();
    if shape
        .original_words()
        .iter()
        .any(|word| word.group().expand)
    {
        return None;
    }
    let active = shape
        .original_words()
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, word)| word.span().start() <= cursor && cursor <= word.span().end())
        .map(|(index, _)| index - 1)
        .or_else(|| {
            crate::original_oo::instance_completion::completion_gap(
                source,
                shape.original_words().last()?.span().end(),
                cursor,
                current.config(),
            )
            .then_some(shape.original_words().len().checked_sub(1)?)
        })?;
    let arguments = shape
        .original_words()
        .iter()
        .skip(1)
        .map(|word| {
            tcl_syntax::naming::vendor_source_literal_units(
                shape.original_head().policy(),
                word,
                tcl_syntax::naming::VendorSourceNamePurpose::SourceName,
            )
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .map(str::to_owned)
        })
        .collect();
    let options = shape
        .source_completion_options(
            current.registry(),
            tcl_compiler::registry_invocation::InvocationMetadataContext::for_source_input(
                current.registry(),
                analysis.resolved_input.as_ref()?,
                current.config(),
                Some(current.profile()),
            )?,
        )
        .unwrap_or_default();
    Some(SelectedContext {
        options,
        spec: shape
            .context()
            .resolve_spec(current.registry(), shape.command())?
            .clone(),
        arguments,
        active,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_compiler::analyser::Analyser;

    fn logical_analysis(
        source: &str,
        environment: &str,
        store: std::sync::Arc<tcl_registry::CommandRegistry>,
    ) -> AnalysisResult {
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
        let context = std::sync::Arc::new(
            tcl_registry::model::ingress::static_context_for(environment).with_command_store(store),
        );
        Analyser::new()
            .with_resolved_input(tcl_compiler::analyser::ResolvedAnalysisInput::new(
                profile, profile, context, config,
            ))
            .analyse(source, profile.name)
    }
}
