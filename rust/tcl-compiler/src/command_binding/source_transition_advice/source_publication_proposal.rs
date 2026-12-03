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

//! Conditional proposals for new source publications retain their whole source timeline.

use super::{
    AdviceCell, AdviceGraph, AdviceNamingPolicy, AdvicePublicationPurpose,
    OriginalSourceCataloguePurpose, OriginalSourceTransitionSeed, SourceAdviceQuery,
    original_words, registry_words,
};
use std::cell::Cell;
use tcl_core_types::{ByteCommandSlot, ByteNamespacePath};
use tcl_lexer::{LexerConfig, NativeWord, SourceImage, Span};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::{
    CommandBindingDefinitionKind, CommandBindingTransition, model::ContextRegistry,
};

/// A conditional proposal for a new root source procedure. This retains source
/// collision and constructor premises, without proving a physical vacant slot,
/// executing the template or permitting an edit. Callers own diagnostic and edit
/// applicability independently.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalSourcePublicationProposal {
    image: SourceImage,
    input: ResolvedAnalysisInput,
    template: SourceImage,
    call: SourceImage,
    publication: ByteCommandSlot,
}

impl OriginalSourcePublicationProposal {
    /// Exact source/configuration and independently selected authoring context.
    #[must_use]
    pub fn matches_source(&self, image: &SourceImage, input: &ResolvedAnalysisInput) -> bool {
        &self.image == image && &self.input == input
    }

    /// Conditional source coordinate for the proposed definition, never a live slot.
    #[must_use]
    pub fn source_publication(&self) -> &ByteCommandSlot {
        &self.publication
    }

    /// The proposed source, distinct from the retained original document.
    #[must_use]
    pub fn template(&self) -> &SourceImage {
        &self.template
    }

    /// The proposed call syntax, without a reached argv or handler.
    #[must_use]
    pub fn call(&self) -> &SourceImage {
        &self.call
    }
}

#[derive(Debug)]
struct GeneratedCommandRequirement {
    slot: ByteCommandSlot,
    descriptor: String,
}

#[derive(Clone, Copy)]
pub(super) struct PublicationProposalQuery<'a> {
    publication: &'a ByteCommandSlot,
    commands: &'a [GeneratedCommandRequirement],
    admitted: &'a Cell<bool>,
}

impl PublicationProposalQuery<'_> {
    pub(super) fn withdraw(self) {
        self.admitted.set(false);
    }

    pub(super) fn observe(self, graph: &AdviceGraph) {
        if graph.cells.contains_key(self.publication)
            || !graph.uncertain_operations.is_empty()
            || graph.unknown_paths.contains(&ByteNamespacePath::root())
            || !self.commands.iter().all(|requirement| {
                matches!(graph.cells.get(&requirement.slot),
                    Some(AdviceCell::Descriptor(descriptor, lineage))
                    if descriptor == &requirement.descriptor && lineage.is_empty())
            })
        {
            self.admitted.set(false);
        }
    }
}

fn original_plan(
    image: &SourceImage,
    span: Span,
    config: LexerConfig,
) -> Option<Vec<Vec<NativeWord>>> {
    let plan = tcl_lexer::native_script_words_in(image.clone(), span, config).ok()?;
    plan.fatal_tail.is_none().then(|| {
        plan.commands
            .into_iter()
            .map(|command| command.words)
            .collect()
    })
}

fn has_executable_source_part(word: &NativeWord) -> bool {
    word.executable_parts().all_parts().any(|part| {
        matches!(
            part.part,
            tcl_lexer::ExecutablePart::Command { .. }
                | tcl_lexer::ExecutablePart::Expression { .. }
                | tcl_lexer::ExecutablePart::ParseError(_)
        )
    })
}

fn generated_requirements(
    template: &SourceImage,
    config: LexerConfig,
    graph: &AdviceGraph,
    context: &ContextRegistry,
) -> Option<(ByteCommandSlot, Vec<GeneratedCommandRequirement>)> {
    // This purpose currently owns one unqualified root procedure and its flat
    // original body. Namespace constructors and nested script phases require
    // their own source correspondence before they can extend this inventory.
    let roots = original_plan(
        template,
        Span::new(0, u32::try_from(template.len()).ok()?),
        config,
    )?;
    let [root] = roots.as_slice() else {
        return None;
    };
    let mut pending = vec![(root.clone(), true)];
    let mut publication = None;
    let mut requirements = Vec::new();
    while let Some((native, declaration)) = pending.pop() {
        let written = original_words(&native, &graph.policy)?;
        let head = written.first()?.input.as_ref()?;
        let (descriptor, prefix, lineage) = graph.resolve(head)?;
        if !prefix.is_empty() || !lineage.is_empty() {
            return None;
        }
        let arguments = registry_words(written.get(1..)?);
        let resolution =
            tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                context.commands().facts(),
                Some(context.context()),
                tcl_registry::InvocationWords::structured(
                    tcl_registry::InvocationWord::Literal(&descriptor),
                    &arguments,
                )
                .with_dialect(graph.dialect),
                tcl_dialect::model::InvocationRealm::RuleLoader,
            );
        let schema = resolution.resolved()?;
        schema
            .facts()
            .arity_accepts_frozen_arguments()
            .filter(|accepts| *accepts)?;
        let (roles, complete) = schema.authored_logical_source_argument_roles();
        complete.then_some(())?;
        requirements.push(GeneratedCommandRequirement {
            slot: graph.lookup_head_key(head.bytes())?,
            descriptor: descriptor.clone(),
        });
        if declaration {
            let layout = schema.authored_source_procedure_arguments()?;
            if schema
                .semantics
                .body_interpreter
                .resolve(schema.words.arguments())
                != tcl_registry::world_effect::InterpreterScope::Current
            {
                return None;
            }
            let transitions = schema.state_transitions();
            let mut definitions =
                transitions
                    .command_bindings()
                    .filter_map(|transition| match transition {
                        CommandBindingTransition::Define {
                            name,
                            kind: CommandBindingDefinitionKind::Procedure,
                        } => Some(name),
                        _ => None,
                    });
            let name_argument = definitions.next()?.argument_index()?;
            (name_argument == layout.name).then_some(())?;
            let name = written.get(name_argument.checked_add(1)?)?.input.as_ref()?;
            definitions.next().is_none().then_some(())?;
            let slot = graph.publication_key(name.bytes(), AdvicePublicationPurpose::Define)?;
            (slot.namespace == ByteNamespacePath::root()).then_some(())?;
            publication = Some(slot);
            let mut bodies = roles
                .iter()
                .filter(|(_, role)| *role == tcl_registry::ArgRole::Body);
            let &(ordinal, _) = bodies.next()?;
            bodies.next().is_none().then_some(())?;
            let argument = schema
                .semantics
                .argument_offset
                .checked_add(usize::from(ordinal))?;
            (argument == layout.body).then_some(())?;
            let word = native.get(argument.checked_add(1)?)?;
            let body = crate::registry_invocation::original_written_script_body_span(word)?;
            pending.extend(
                original_plan(template, body, config)?
                    .into_iter()
                    .map(|words| (words, false)),
            );
        } else if roles.iter().any(|(_, role)| role.has_script_timing())
            || native.iter().any(has_executable_source_part)
        {
            return None;
        }
    }
    Some((publication?, requirements))
}

fn generated_call_matches(
    call: &SourceImage,
    config: LexerConfig,
    publication: &ByteCommandSlot,
) -> Option<()> {
    let roots = original_plan(call, Span::new(0, u32::try_from(call.len()).ok()?), config)?;
    let [words] = roots.as_slice() else {
        return None;
    };
    let [word] = words.as_slice() else {
        return None;
    };
    let arena = word.executable_parts();
    let [part] = arena.list(arena.root()) else {
        return None;
    };
    let tcl_lexer::ExecutablePart::Command { body } = part.part else {
        return None;
    };
    let children = original_plan(call, body, config)?;
    let [words] = children.as_slice() else {
        return None;
    };
    let [head, _argument] = words.as_slice() else {
        return None;
    };
    let bytes = tcl_syntax::word_rules::original_static_word_unicode_value(head)?;
    (tcl_syntax::naming::authored_source_command_slot(&ByteNamespacePath::root(), &bytes).as_ref()
        == Some(publication))
    .then_some(())
}

impl OriginalSourceTransitionSeed {
    pub(crate) fn original_logical_publication_proposal(
        &self,
        input: &ResolvedAnalysisInput,
        template: &str,
        call: &str,
    ) -> Option<OriginalSourcePublicationProposal> {
        if !input.has_logical_source_name_context()
            || self.logical_input.as_ref() != Some(input)
            || self.baseline.logical_source_input.as_ref() != Some(input)
            || self.baseline.metadata_context.source_analysis_input() != Some(input)
            || self.baseline.native_entry.is_some()
            || self.baseline.hosted_execution_context.is_some()
            || self.baseline.vendor_source_input.is_some()
            || self.baseline.unknown_entry
        {
            return None;
        }
        let context = input.borrowed_context_registry();
        let prepared = self
            .prepare_source_advice_tape(context, OriginalSourceCataloguePurpose::CompleteProgram)?;
        let graph = self.initial_source_advice_graph(context, &prepared.policy)?;
        matches!(prepared.policy, AdviceNamingPolicy::Logical(_)).then_some(())?;
        let template = SourceImage::document(template);
        let call = SourceImage::document(call);
        let (publication, commands) =
            generated_requirements(&template, self.config, &graph, context)?;
        generated_call_matches(&call, self.config, &publication)?;
        let admitted = Cell::new(true);
        let query = PublicationProposalQuery {
            publication: &publication,
            commands: &commands,
            admitted: &admitted,
        };
        self.prepare_for_query(
            context,
            OriginalSourceCataloguePurpose::CompleteProgram,
            Some(SourceAdviceQuery::Publication(query)),
        )?;
        admitted.get().then(|| OriginalSourcePublicationProposal {
            image: self.origin.source_image().clone(),
            input: input.clone(),
            template,
            call,
            publication,
        })
    }
}

impl crate::command_binding::SourceCommandBindings {
    pub(crate) fn original_logical_publication_proposal(
        &self,
        input: &ResolvedAnalysisInput,
        template: &str,
        call: &str,
    ) -> Option<OriginalSourcePublicationProposal> {
        self.original_source_transition_seed()?
            .original_logical_publication_proposal(input, template, call)
    }
}
