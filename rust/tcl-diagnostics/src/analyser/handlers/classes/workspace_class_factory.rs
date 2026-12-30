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

//! The workspace factory index read under a pinned release.

use super::super::super::original_definer::logical_arguments_match;
use super::super::super::state::Analyser;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::declarations::ClassDef;
use tcl_lexer::Token;
use tcl_model::class_factories::ClassFactory;

impl Analyser {
    /// The workspace factory a head names under a pinned release: the head
    /// is absent from this document's closed command world, or a class only
    /// another document creates, and the first of its ordered lookup candidates
    /// the workspace index carries is a metaclass another document publishes. A
    /// head this document may bind, an unknown command world or a computed word
    /// abstain.
    pub(super) fn workspace_class_factory_at_release(
        &self,
        args: &[String],
        arg_tokens: &[Token],
        cmd_tok: Token,
    ) -> Option<(ClassFactory, Vec<tcl_lexer::NativeWord>)> {
        let index = self.workspace_class_factories.as_ref()?;
        let call_tokens = std::iter::once(cmd_tok)
            .chain(arg_tokens.iter().copied())
            .collect::<Vec<_>>();
        let tokens = self.retained_invocation_tokens(cmd_tok.span.start(), &call_tokens)?;
        let binding = tokens.source_binding()?;
        // The workspace's class table may already bind the head to the other
        // document's class.
        let absent = binding.targets.is_empty() && binding.may_be_absent;
        let sibling = || {
            let target = binding.proved_target()?;
            (target.kind == tcl_names::command::BindingKind::Class
                && target.prepended.is_empty()
                && !self.result.all_classes.contains_key(&target.command))
            .then_some(())
        };
        absent.then_some(()).or_else(sibling)?;
        let input = binding.original_head_name_input(&tokens)?;
        matches!(
            input,
            tcl_binding::signature_scan::scope::SignatureSourceNameInput::OriginalWord(_)
        )
        .then_some(())?;
        let lookup = binding.original_command_lookup(&tokens, &input)?;
        let [candidates] = lookup.candidates() else {
            return None;
        };
        let recipe = lookup.policy().recipe();
        let foreign = candidates.iter().find_map(|slot| {
            index.get(&tcl_syntax::naming::native_command_source_spelling(
                recipe, slot,
            )?)
        })?;
        Some((
            self.foreign_factory_at_call(foreign, arg_tokens)?,
            self.original_call_arguments(&call_tokens, args, arg_tokens)?,
        ))
    }

    fn original_call_arguments(
        &self,
        call_tokens: &[Token],
        args: &[String],
        arg_tokens: &[Token],
    ) -> Option<Vec<tcl_lexer::NativeWord>> {
        let image = tcl_lexer::SourceImage::document(&self.source);
        let config = self.file_lexer_config();
        let words = call_tokens
            .iter()
            .map(|token| {
                self.head_identities
                    .original_written_word_at_span_in_source(&image, token.span, config)
                    .map(|(word, _)| word)
            })
            .collect::<Option<Vec<_>>>()?;
        logical_arguments_match(&words, args, arg_tokens).then_some(())?;
        Some(words.into_iter().skip(1).collect())
    }

    /// The factory of a head that is proved to be a class of this document
    /// which a user metaclass made: `Meta create N {superclass oo::class}`,
    /// then `N create Widget {…}`.
    pub(super) fn manufactured_class_factory(
        &self,
        args: &[String],
        arg_tokens: &[Token],
        cmd_tok: Token,
    ) -> Option<(ClassFactory, Vec<tcl_lexer::NativeWord>)> {
        let call_tokens = std::iter::once(cmd_tok)
            .chain(arg_tokens.iter().copied())
            .collect::<Vec<_>>();
        let tokens = self.retained_invocation_tokens(cmd_tok.span.start(), &call_tokens)?;
        let target = tokens.source_binding()?.proved_target()?;
        (target.kind == tcl_names::command::BindingKind::Class && target.prepended.is_empty())
            .then_some(())?;
        let class = self.result.all_classes.get(&target.command)?;
        Some((
            class.factory.clone()?,
            self.original_call_arguments(&call_tokens, args, arg_tokens)?,
        ))
    }

    /// The factory that a class made by a user metaclass is, with its
    /// superclasses read by name: such a class keeps no superclass proof. One
    /// that changes how its classes are made abstains.
    pub(super) fn factory_by_name(&self, class: &ClassDef) -> Option<ClassFactory> {
        let registry = self.registry.as_deref()?.facts();
        // Whether a computed name is ever created rests on the calls around it.
        let computed = self
            .source
            .get(class.name_span.as_range())
            .is_none_or(tcl_syntax::naming::is_dynamic_word);
        if computed
            || class.metaclass.is_empty()
            || self.definition_grammar(&class.metaclass).is_some()
        {
            return None;
        }
        let classes = &self.result.all_classes;
        let mut root = None;
        let mut visited = std::collections::HashSet::from([class.qualified_name.as_str()]);
        let mut pending = vec![class];
        while let Some(class) = pending.pop() {
            if class.inheritance_unknown
                || class.member_set_incomplete
                || !class.mixins.is_empty()
                || !class.class_object_relations.is_empty()
                || !class.class_filters.is_empty()
                || !class.class_methods.is_empty()
                || !class.class_unexports.is_empty()
            {
                return None;
            }
            for written in &class.superclasses {
                let parent = super::super::super::class_hierarchy::resolved_relation(
                    &class.qualified_name,
                    class,
                    written,
                    classes,
                )
                .and_then(|key| classes.get(&key));
                if let Some(parent) = parent {
                    if visited.insert(&parent.qualified_name) {
                        pending.push(parent);
                    }
                    continue;
                }
                let spec = registry.get(written)?;
                if spec.traits.contains(tcl_registry::Traits::IS_OO_METACLASS) {
                    root = Some(spec);
                }
            }
        }
        let root = root?;
        Some(ClassFactory {
            root_metaclass: root.name.to_owned(),
            overrides: std::collections::BTreeMap::new(),
            exported_manufacturers: root
                .definition_body?
                .manufacturers
                .iter()
                .filter(|method| {
                    method.visibility == tcl_registry::definer::MemberVisibility::Exported
                })
                .map(|method| method.keyword.to_owned())
                .collect(),
            unknown_binds_instance: false,
        })
    }
}
