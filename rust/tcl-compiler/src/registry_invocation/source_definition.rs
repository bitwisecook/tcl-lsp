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

use crate::command_binding::ir::CommandTokens;
use crate::command_binding::ir_facts::CommandTokensBinding;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::ArgRole;
use tcl_registry::facts::FactView;

/// Selected original definition syntax, without a handler or entered frame.
pub(crate) struct OriginalLogicalSourceDefinitionLayout {
    pub(crate) descriptor: tcl_registry::CanonicalCommandDescriptorKey<'static>,
    pub(crate) grammar: &'static tcl_registry::definer::DefinitionBodyGrammar,
    pub(crate) name_word: usize,
    pub(crate) body_word: usize,
    pub(crate) per_object: bool,
}

pub(crate) fn original_logical_source_definition_layout(
    registry: FactView<'_>,
    input: &ResolvedAnalysisInput,
    tokens: &CommandTokens,
) -> Option<OriginalLogicalSourceDefinitionLayout> {
    let binding = tokens.source_binding()?;
    // A stronger layout keeps its own terminal selection route.
    if binding.has_original_source_layout_owner() {
        return None;
    }
    let words = binding.original_logical_source_words(tokens, input, registry)?;
    original_source_definition_layout_from_selected_words(&words, input, tokens)
}

/// Selected source layout data shared by fallback and stronger original owners.
/// The caller retains the actual words/input; this issues no definition or body.
pub(crate) fn original_source_definition_layout_from_selected_words(
    words: &super::source_structure::OriginalRegistryWords,
    input: &ResolvedAnalysisInput,
    tokens: &CommandTokens,
) -> Option<OriginalLogicalSourceDefinitionLayout> {
    input.has_logical_source_name_context().then_some(())?;
    if words.origins().len() != tokens.words().len()
        || !words
            .origins()
            .iter()
            .enumerate()
            .all(|(index, origin)| *origin == super::InvocationWordOrigin::Written(index))
    {
        return None;
    }
    let mut bodies = words
        .written_argument_roles()
        .into_iter()
        .filter_map(|(index, role)| (role == ArgRole::Body).then_some(index));
    let body = bodies.next()?;
    if bodies.next().is_some() {
        return None;
    }
    let original = words.operands().get(body)?.as_ref()?.word()?;
    if original.group().kind != tcl_lexer::WordKind::Braced || original.group().expand {
        return None;
    }
    super::original_written_script_body_span(original)?;
    words.with_source_schema(input.borrowed_context_registry(), |schema| {
        let grammar = schema.authored_source_definition_body_grammar()?;
        let (_, complete) = schema.authored_logical_source_argument_roles();
        if !complete
            || schema.facts().arity_accepts_frozen_arguments() != Some(true)
            || !grammar.profile.manufactures_runtime_commands()
            || !schema.authored_source_script_arguments()?.contains(&body)
        {
            return None;
        }
        let name = schema
            .state_transitions()
            .facts()
            .iter()
            .find_map(|fact| match &fact.transition {
                tcl_registry::StateTransition::ObjectDispatch(
                    tcl_registry::ObjectDispatchTransition::Configure { target, .. },
                ) => target.argument_index(),
                _ => None,
            })
            .or_else(|| {
                schema
                    .authored_source_command_publication()
                    .map(|name| name.argument)
            })?;
        let name_word = match words.origins().get(name.checked_add(1)?)? {
            super::InvocationWordOrigin::Written(written) => *written,
            _ => return None,
        };
        (name_word < tokens.words().len()).then_some(OriginalLogicalSourceDefinitionLayout {
            descriptor: schema.descriptor_key(),
            grammar,
            name_word,
            body_word: body.checked_add(1)?,
            per_object: schema.authored_source_descriptors().command.analyser_hook
                == Some(tcl_registry::hooks::AnalyserHookId::OoObjdefine),
        })
    })?
}
