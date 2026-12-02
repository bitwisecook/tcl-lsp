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

//! Original list-built command-prefix syntax retains its actual source producer.

use super::{
    AdviceGraph, AdviceInvocation, AdviceInvocationContext, OriginalSourceCommandTransition,
    OriginalSourceCommandTransitionAdvice, OriginalSourceTransitionAdviceTape,
    SourceAdviceNameInput, SourceAdviceWord, SourceCommandTransitionObligation, original_words,
    registry_words,
};
use std::sync::Arc;
use tcl_lexer::{ExecutablePart, NativeWord, SourceImage};
use tcl_registry::{ArgRole, InvocationWord, InvocationWords, Traits};

/// Conditional target words of a selected original list builder. The result is
/// authored data: neither a deferred parent nor a future invocation is issued.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalSourceAuthoredCommandPrefix {
    producer: Arc<OriginalSourceCommandTransitionAdvice>,
    target: SelectedSourcePrefixTarget,
    member_body: Option<Arc<crate::registry_invocation::OriginalSourceDefinitionMemberScriptBody>>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct SelectedSourcePrefixTarget {
    head: SourceAdviceNameInput,
    command: String,
    arguments: Vec<SourceAdviceWord>,
    roles: Option<Vec<(usize, ArgRole)>>,
    lineage: Vec<Arc<OriginalSourceCommandTransition>>,
    obligations: Vec<SourceCommandTransitionObligation>,
}
impl OriginalSourceAuthoredCommandPrefix {
    /// Exact selected builder before its source transitions; not a result object.
    #[must_use]
    pub fn producer(&self) -> &OriginalSourceCommandTransitionAdvice {
        &self.producer
    }
    /// Genuine original member script, when this builder is source-only body data.
    #[must_use]
    pub fn definition_member_body(
        &self,
    ) -> Option<&crate::registry_invocation::OriginalSourceDefinitionMemberScriptBody> {
        self.member_body.as_deref()
    }
    pub(super) fn retain_definition_member_body(
        mut self,
        body: Arc<crate::registry_invocation::OriginalSourceDefinitionMemberScriptBody>,
        context: &tcl_registry::model::ContextRegistry,
    ) -> Option<Self> {
        let first = self.producer.original_words().first()?;
        let last = self.producer.original_words().last()?;
        let region = body.content_span();
        if !body.matches_source(first.image(), first.config())
            || !body.matches_context(context)
            || first.span().start() < region.start()
            || last.span().end() > region.end()
            || !matches!(
                body.member_row()?.effect,
                tcl_registry::definer::MemberEffect::Callable { .. }
            )
        {
            return None;
        }
        self.member_body = Some(body);
        if !self
            .target
            .obligations
            .contains(&SourceCommandTransitionObligation::ConditionalDeclarationApplicability)
        {
            self.target
                .obligations
                .push(SourceCommandTransitionObligation::ConditionalDeclarationApplicability);
        }
        Some(self)
    }
    /// Conditional target's original source operand; no future lookup or argv.
    #[must_use]
    pub fn original_head(&self) -> &SourceAdviceNameInput {
        &self.target.head
    }
    /// Complete unanimous target roles, independently of successful dispatch.
    #[must_use]
    pub fn roles(&self) -> Option<&[(usize, ArgRole)]> {
        self.target.roles.as_deref()
    }
    /// Target operands keep their own builder or captured declaration geometry.
    #[must_use]
    pub fn original_argument(&self, ordinal: usize) -> Option<&NativeWord> {
        Some(&self.target.arguments.get(ordinal)?.original)
    }
    /// Written ordinals refer to the builder; captured ordinals have no caller word.
    #[must_use]
    pub fn argument_origin(
        &self,
        ordinal: usize,
    ) -> Option<crate::registry_invocation::InvocationWordOrigin> {
        Some(self.target.arguments.get(ordinal)?.origin)
    }
    /// Target alias/move lineage; the builder retains its separate producer lineage.
    #[must_use]
    pub fn lineage(&self) -> &[Arc<OriginalSourceCommandTransition>] {
        &self.target.lineage
    }
    /// Data applicability stays independent of deferred entry and native values.
    #[must_use]
    pub fn obligations(&self) -> &[SourceCommandTransitionObligation] {
        &self.target.obligations
    }
    /// Whole builder input, target operands, configuration and actual context.
    #[must_use]
    pub fn matches_source_context(
        &self,
        image: &SourceImage,
        config: tcl_lexer::LexerConfig,
        context: &tcl_registry::model::ContextRegistry,
    ) -> bool {
        self.producer.matches_source(image, config)
            && self.producer.matches_context(context)
            && self.member_body.as_ref().is_none_or(|body| {
                body.matches_source(image, config) && body.matches_context(context)
            })
            && self
                .target
                .head
                .original_word()
                .is_some_and(|word| word.image() == image && word.config() == config)
            && self.target.arguments.iter().all(|argument| {
                argument.original.image() == image && argument.original.config() == config
            })
    }
    /// Query the retained conditional target under its unchanged full availability.
    /// This grants source roles only, never a future lookup, frame or handler.
    #[must_use]
    pub fn with_source_schema<'r, T>(
        &'r self,
        context: &'r tcl_registry::model::ContextRegistry,
        project: impl FnOnce(&tcl_registry::ResolvedInvocation<'r, '_>) -> T,
    ) -> Option<T> {
        let word = self.producer.original_words().first()?;
        self.matches_source_context(word.image(), word.config(), context)
            .then_some(())?;
        let values = registry_words(&self.target.arguments);
        let resolution =
            tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                context.commands().facts(),
                Some(context.context()),
                InvocationWords::structured(InvocationWord::Literal(&self.target.command), &values)
                    .with_dialect(self.producer.dialect()),
                tcl_dialect::model::InvocationRealm::RuleLoader,
            );
        Some(project(&resolution.resolved()?))
    }
}

/// Conditional source syntax of a command prefix built by one original
/// invocation in an independently selected deferred operand. No value object,
/// dispatch point, future lookup, frame, Normal or edit authority is issued.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalSourceProducedCommandPrefix {
    parent: Arc<OriginalSourceCommandTransitionAdvice>,
    producer: Arc<OriginalSourceCommandTransitionAdvice>,
    head: SourceAdviceNameInput,
    command: String,
    arguments: Vec<SourceAdviceWord>,
    roles: Option<Vec<(usize, ArgRole)>>,
    lineage: Vec<Arc<OriginalSourceCommandTransition>>,
    obligations: Vec<SourceCommandTransitionObligation>,
}
impl OriginalSourceProducedCommandPrefix {
    /// Exact parent schema owns the deferred original command-substitution word.
    #[must_use]
    pub fn parent(&self) -> &OriginalSourceCommandTransitionAdvice {
        &self.parent
    }
    /// Complete original builder invocation, independently of its target words.
    #[must_use]
    pub fn producer(&self) -> &OriginalSourceCommandTransitionAdvice {
        &self.producer
    }
    /// Genuine builder operand that supplies the future command head.
    #[must_use]
    pub const fn original_head(&self) -> &SourceAdviceNameInput {
        &self.head
    }
    /// Selected conditional target descriptor; this is not a reached lookup.
    #[must_use]
    pub fn command(&self) -> &str {
        &self.command
    }
    /// Exact target aliases/moves keep their own prior original operands.
    #[must_use]
    pub fn lineage(&self) -> &[Arc<OriginalSourceCommandTransition>] {
        &self.lineage
    }
    /// Parent, builder and future invocation applicability remain explicit.
    #[must_use]
    pub fn obligations(&self) -> &[SourceCommandTransitionObligation] {
        &self.obligations
    }
    /// Full source, configuration and actual context agree at both producers.
    #[must_use]
    pub fn matches_source_context(
        &self,
        image: &SourceImage,
        config: tcl_lexer::LexerConfig,
        context: &tcl_registry::model::ContextRegistry,
    ) -> bool {
        self.parent.matches_source(image, config)
            && self.parent.matches_context(context)
            && self.producer.matches_source(image, config)
            && self.producer.matches_context(context)
            && self.arguments.iter().all(|argument| {
                argument.original.image() == image && argument.original.config() == config
            })
    }
    pub(crate) fn arguments(&self) -> &[SourceAdviceWord] {
        &self.arguments
    }
    pub(crate) fn roles(&self) -> Option<&[(usize, ArgRole)]> {
        self.roles.as_deref()
    }
}

impl OriginalSourceTransitionAdviceTape {
    pub(crate) fn authored_prefix(
        &self,
        offset: u32,
    ) -> Option<&OriginalSourceAuthoredCommandPrefix> {
        self.authored_prefixes.get(&offset)?.as_ref()
    }
    pub(super) fn merge_authored_prefix(
        &mut self,
        offset: u32,
        prefix: Option<OriginalSourceAuthoredCommandPrefix>,
    ) {
        self.authored_prefixes
            .entry(offset)
            .and_modify(|retained| {
                if retained != &prefix {
                    *retained = None;
                }
            })
            .or_insert(prefix);
    }

    pub(crate) fn produced_prefix(
        &self,
        offset: u32,
    ) -> Option<&OriginalSourceProducedCommandPrefix> {
        self.produced_prefixes.get(&offset)?.as_ref()
    }

    pub(super) fn merge_produced_prefix(
        &mut self,
        offset: u32,
        prefix: Option<OriginalSourceProducedCommandPrefix>,
    ) {
        self.produced_prefixes
            .entry(offset)
            .and_modify(|retained| {
                if retained != &prefix {
                    *retained = None;
                }
            })
            .or_insert(prefix);
    }
}

/// Whole original substitution container and its single original command.
/// Expansion markers retain source geometry only, without an evaluated argc.
pub(crate) struct OriginalSingleCommandSubstitution {
    operand: NativeWord,
    command: tcl_lexer::NativeScriptCommandWords,
}
impl OriginalSingleCommandSubstitution {
    pub(crate) const fn original_operand(&self) -> &NativeWord {
        &self.operand
    }
    pub(crate) const fn command(&self) -> &tcl_lexer::NativeScriptCommandWords {
        &self.command
    }
}

/// One whole original command substitution and its complete single command.
/// The returned vector retains only grammar/geometry; no builder, target,
/// evaluated value, callback, unexpanded argv or body purpose is selected here.
pub(crate) fn original_single_command_substitution_words(
    operand: &NativeWord,
) -> Option<OriginalSingleCommandSubstitution> {
    original_single_command_substitution_words_with_plan(operand, None)
}

pub(crate) fn original_single_command_substitution_words_in_plan(
    plan: &tcl_lexer::NativeScriptWordsPlan,
    operand: &NativeWord,
) -> Option<OriginalSingleCommandSubstitution> {
    original_single_command_substitution_words_with_plan(operand, Some(plan))
}

fn original_single_command_substitution_words_with_plan(
    operand: &NativeWord,
    checked_parent: Option<&tcl_lexer::NativeScriptWordsPlan>,
) -> Option<OriginalSingleCommandSubstitution> {
    // naming.source.original-produced-command-prefix
    // docs/design/analysis/name-resolution-proofs/original-produced-command-prefix.md
    let arena = operand.executable_parts();
    let [part] = arena.list(arena.root()) else {
        return None;
    };
    let ExecutablePart::Command { body } = part.part else {
        return None;
    };
    let mut plan = match checked_parent {
        Some(parent) => parent
            .reborrow_command_substitution_plan(operand, body)
            .ok()?,
        None => tcl_lexer::native_script_words_in(operand.image().clone(), body, operand.config())
            .ok()?,
    };
    if plan.fatal_tail.is_some() || plan.commands.len() != 1 {
        return None;
    }
    Some(OriginalSingleCommandSubstitution {
        operand: operand.clone(),
        command: plan.commands.pop()?,
    })
}

pub(super) struct SelectedPrefixWords {
    pub(super) head: SourceAdviceNameInput,
    pub(super) arguments: Vec<SourceAdviceWord>,
    pub(super) command: String,
    pub(super) lineage: Vec<Arc<OriginalSourceCommandTransition>>,
}

impl AdviceInvocationContext<'_> {
    /// Retain authored data at the actual builder point, with no deferred parent.
    pub(super) fn retain_authored_command_prefix(
        &self,
        tape: &mut OriginalSourceTransitionAdviceTape,
        invocation: AdviceInvocation<'_>,
        graph: &AdviceGraph,
        schema: &tcl_registry::ResolvedInvocation<'_, '_>,
        retained_producer: Option<&OriginalSourceCommandTransitionAdvice>,
    ) {
        // naming.source.original-authored-command-prefix-data
        // docs/design/analysis/name-resolution-proofs/source-original-authored-command-prefix-data.md
        if tape.authored_prefixes.len() >= 256
            || !schema
                .semantics
                .traits
                .contains(Traits::BUILDS_COMMAND_PREFIX)
            || schema.semantics.native_result
                != Some(
                    tcl_registry::native_result::NativeResultContract::ListArguments { from: 0 },
                )
            || schema.semantics.argument_offset != 0
            || schema.facts().arity_accepts_frozen_arguments() != Some(true)
            || invocation.native.iter().any(|word| word.group().expand)
        {
            return;
        }
        let Some(offset) = invocation.native.first().map(|word| word.span().start()) else {
            return;
        };
        let prefix = (|| {
            let producer = Arc::new(
                retained_producer
                    .cloned()
                    .or_else(|| self.schema_advice(invocation, graph, schema))?,
            );
            let selected = Self::selected_prefix_arguments(invocation.arguments, graph)?;
            let target = self.selected_prefix_target(
                &producer,
                selected,
                SourceCommandTransitionObligation::AuthoredCommandPrefixApplicability,
            )?;
            Some(OriginalSourceAuthoredCommandPrefix {
                producer,
                target,
                member_body: None,
            })
        })();
        tape.merge_authored_prefix(offset, prefix);
    }

    pub(super) fn retain_produced_command_prefixes(
        &self,
        tape: &mut OriginalSourceTransitionAdviceTape,
        invocation: AdviceInvocation<'_>,
        graph: &AdviceGraph,
        schema: &tcl_registry::ResolvedInvocation<'_, '_>,
        retained_parent: Option<&OriginalSourceCommandTransitionAdvice>,
    ) {
        // naming.source.original-produced-command-prefix
        // docs/design/analysis/name-resolution-proofs/original-produced-command-prefix.md
        if schema.semantics.body_interpreter.resolve_with(|ordinal| {
            std::str::from_utf8(invocation.arguments.get(ordinal)?.value.as_deref()?).ok()
        }) != tcl_registry::world_effect::InterpreterScope::Current
        {
            return;
        }
        let positions = match self.policy {
            super::AdviceNamingPolicy::Logical(_) => {
                schema.authored_logical_source_plain_script_arguments()
            }
            super::AdviceNamingPolicy::Native(_) => schema.authored_source_plain_script_arguments(),
        };
        let Some(positions) = positions else {
            return;
        };
        let Some(parent) = retained_parent
            .cloned()
            .or_else(|| self.schema_advice(invocation, graph, schema))
        else {
            return;
        };
        let parent = Arc::new(parent);
        for ordinal in positions {
            let Some(argument) = invocation.arguments.get(ordinal) else {
                continue;
            };
            if !matches!(
                argument.origin,
                crate::registry_invocation::InvocationWordOrigin::Written(_)
            ) || argument.original.group().expand
                || tape.produced_prefixes.len() >= 256
            {
                continue;
            }
            if let Some(prefix) =
                self.produced_prefix(Arc::clone(&parent), &argument.original, graph)
            {
                tape.merge_produced_prefix(prefix.producer.site().offset, Some(prefix));
            }
        }
    }

    pub(super) fn selected_prefix_words(
        &self,
        native: &[NativeWord],
        graph: &AdviceGraph,
    ) -> Option<SelectedPrefixWords> {
        let written = original_words(native, self.policy)?;
        if native.iter().any(|word| word.group().expand) {
            return None;
        }
        Self::selected_prefix_arguments(&written, graph)
    }

    fn selected_prefix_arguments(
        written: &[SourceAdviceWord],
        graph: &AdviceGraph,
    ) -> Option<SelectedPrefixWords> {
        let head = written.first()?.input.as_ref()?.clone();
        if written.iter().any(|word| word.original.group().expand) {
            return None;
        }
        let (command, mut arguments, lineage) = graph.resolve(&head)?;
        for (ordinal, argument) in arguments.iter_mut().enumerate() {
            argument.origin =
                crate::registry_invocation::InvocationWordOrigin::BindingPrefix(ordinal);
        }
        arguments.extend_from_slice(written.get(1..)?);
        Some(SelectedPrefixWords {
            head,
            arguments,
            command,
            lineage,
        })
    }

    fn produced_prefix(
        &self,
        parent: Arc<OriginalSourceCommandTransitionAdvice>,
        operand: &NativeWord,
        graph: &AdviceGraph,
    ) -> Option<OriginalSourceProducedCommandPrefix> {
        let substitution =
            crate::command_binding::original_single_command_substitution_words(operand)?;
        if substitution.original_operand().group().expand {
            return None;
        }
        let builder = substitution.command();
        let SelectedPrefixWords {
            head,
            arguments,
            command,
            lineage,
        } = self.selected_prefix_words(&builder.words, graph)?;
        if arguments.iter().enumerate().any(|(ordinal, argument)| {
            argument.origin
                != crate::registry_invocation::InvocationWordOrigin::Written(ordinal + 1)
        }) {
            return None;
        }
        let values = registry_words(&arguments);
        let resolution =
            tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                self.context.commands().facts(),
                Some(self.context.context()),
                InvocationWords::structured(InvocationWord::Literal(&command), &values)
                    .with_dialect(self.dialect),
                tcl_dialect::model::InvocationRealm::RuleLoader,
            );
        let schema = resolution.resolved()?;
        if !schema
            .semantics
            .traits
            .contains(Traits::BUILDS_COMMAND_PREFIX)
            || schema.semantics.native_result
                != Some(
                    tcl_registry::native_result::NativeResultContract::ListArguments { from: 0 },
                )
            || schema.facts().arity_accepts_frozen_arguments() != Some(true)
        {
            return None;
        }
        let producer = self.schema_advice(
            AdviceInvocation {
                native: &builder.words,
                head: &head,
                arguments: &arguments,
                lineage: &lineage,
            },
            graph,
            &schema,
        )?;
        self.produced_target(parent, Arc::new(producer), builder.words.get(1..)?, graph)
    }

    fn produced_target(
        &self,
        parent: Arc<OriginalSourceCommandTransitionAdvice>,
        producer: Arc<OriginalSourceCommandTransitionAdvice>,
        native: &[NativeWord],
        graph: &AdviceGraph,
    ) -> Option<OriginalSourceProducedCommandPrefix> {
        let selected = self.selected_prefix_words(native, graph)?;
        let target = self.selected_prefix_target(
            &producer,
            selected,
            SourceCommandTransitionObligation::ProducedCommandPrefixApplicability,
        )?;
        let mut obligations = parent.obligations().to_vec();
        for obligation in &target.obligations {
            if !obligations.contains(obligation) {
                obligations.push(obligation.clone());
            }
        }
        Some(OriginalSourceProducedCommandPrefix {
            parent,
            producer,
            head: target.head,
            command: target.command,
            arguments: target.arguments,
            roles: target.roles,
            lineage: target.lineage,
            obligations,
        })
    }

    fn selected_prefix_target(
        &self,
        producer: &OriginalSourceCommandTransitionAdvice,
        selected: SelectedPrefixWords,
        purpose: SourceCommandTransitionObligation,
    ) -> Option<SelectedSourcePrefixTarget> {
        let SelectedPrefixWords {
            head,
            arguments,
            command,
            lineage,
        } = selected;
        let values = registry_words(&arguments);
        let resolution =
            tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                self.context.commands().facts(),
                Some(self.context.context()),
                InvocationWords::structured(InvocationWord::Literal(&command), &values)
                    .with_dialect(self.dialect),
                tcl_dialect::model::InvocationRealm::RuleLoader,
            );
        let schema = resolution.resolved()?;
        let (roles, complete) = self.authored_roles(&schema);
        let roles = complete
            .then(|| {
                roles
                    .into_iter()
                    .map(|(ordinal, role)| {
                        schema
                            .semantics
                            .argument_offset
                            .checked_add(usize::from(ordinal))
                            .map(|ordinal| (ordinal, role))
                    })
                    .collect::<Option<Vec<_>>>()
            })
            .flatten();
        let mut obligations = producer.obligations().to_vec();
        if !lineage.is_empty()
            && !obligations
                .contains(&SourceCommandTransitionObligation::WrittenTransitionApplicability)
        {
            obligations.push(SourceCommandTransitionObligation::WrittenTransitionApplicability);
        }
        obligations.push(purpose);
        Some(SelectedSourcePrefixTarget {
            head,
            command: schema.canonical_command.to_owned(),
            arguments,
            roles,
            lineage,
            obligations,
        })
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn substitution_geometry_keeps_expansion_and_declines_compound_or_multiple_commands() {
        // naming.source.original-produced-command-prefix
        // docs/design/analysis/name-resolution-proofs/original-produced-command-prefix.md
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl9.1").analyser_profile();
        let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
        for (source, expected, expanded) in [
            ("set x [list source file.tcl]", true, false),
            ("set x {*}[list source file.tcl]", true, true),
            ("set x prefix[list source file.tcl]", false, false),
            ("set x [list source file.tcl; list other]", false, false),
        ] {
            let plan = tcl_lexer::native_script_words_in(
                tcl_lexer::SourceImage::document(source),
                tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
                config,
            )
            .unwrap();
            let operand = &plan.commands[0].words[2];
            let captured = super::original_single_command_substitution_words(operand);
            assert_eq!(captured.is_some(), expected, "{source}");
            if let Some(captured) = captured {
                assert_eq!(captured.original_operand(), operand);
                assert_eq!(captured.original_operand().group().expand, expanded);
                assert_eq!(captured.command().words[0].bytes(), b"list");
            }
        }
    }
}
