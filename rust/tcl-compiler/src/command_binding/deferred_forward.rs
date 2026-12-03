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

//! Original forward prefix storage, separate from future target dispatch.

use super::{Arc, BTreeMap, SourceExecutionContext};
use crate::signature_scan::scope::SignatureSourceNameInput;
use tcl_core_types::NameBytes;
use tcl_names::origin::ExecutedScriptSource;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct OriginalForwardMethod {
    name: SignatureSourceNameInput,
    prefix: Vec<SignatureSourceNameInput>,
}

pub(super) type OriginalForwardEntries = BTreeMap<NameBytes, OriginalForwardMethod>;

impl OriginalForwardMethod {
    pub(super) fn name_input(&self) -> &SignatureSourceNameInput {
        &self.name
    }

    pub(super) fn target_input(&self) -> Option<&SignatureSourceNameInput> {
        self.prefix.first()
    }

    pub(super) fn closed_for_policy(&self, policy: tcl_syntax::naming::NamePolicyProtocol) -> bool {
        !self.prefix.is_empty()
            && self.name.policy() == policy
            && self.name.original_word_key().is_some()
            && policy.recipe().oo_method_input(self.name.bytes()).is_ok()
            && self
                .prefix
                .iter()
                .all(|input| input.policy() == policy && input.original_word_key().is_some())
    }
}

pub(super) fn original_forward_method(
    grammar: &tcl_registry::definer::DefinitionBodyGrammar,
    definition: &ExecutedScriptSource,
    words: &crate::command_binding::ir::CommandTokens,
    offset: u32,
    dialect: tcl_native_model::InvocationDialect,
    policy: tcl_syntax::naming::NamePolicyProtocol,
    context: SourceExecutionContext<'_>,
) -> Option<OriginalForwardMethod> {
    // naming.tcloo.original-forward-registration-prefix
    // docs/design/analysis/name-resolution-proofs/tcloo-original-forward-registration-prefix.md
    let values = super::source_effective_words(words.words(), Some(dialect), None);
    let member = grammar.member(values.first()?.as_registry_word().literal()?)?;
    let recipe =
        grammar.native_deferred_forward_setter(member, dialect, values.len().checked_sub(1)?)?;
    if policy.recipe() != recipe || values.len() != words.words().len() {
        return None;
    }
    let inputs = (1..words.words().len())
        .map(|ordinal| {
            super::deferred_method::original_member_input(
                &definition.origin,
                words,
                offset,
                ordinal,
                policy,
                context.config,
            )
        })
        .collect::<Option<Vec<_>>>()?;
    let (name, prefix) = inputs.split_first()?;
    let retained = OriginalForwardMethod {
        name: name.clone(),
        prefix: prefix.to_vec(),
    };
    retained.closed_for_policy(policy).then_some(retained)
}

pub(super) fn retained_forward_methods(
    grammar: &tcl_registry::definer::DefinitionBodyGrammar,
    definition: &ExecutedScriptSource,
    map: &tcl_lexer::SourceMap<'_>,
    segments: &[tcl_source::segment::SegmentedCommand],
    dialect: Option<tcl_native_model::InvocationDialect>,
    source: super::deferred_method::MethodParameterSource,
    context: SourceExecutionContext<'_>,
) -> Arc<OriginalForwardEntries> {
    let mut forwards = OriginalForwardEntries::new();
    for segment in segments {
        let words =
            crate::command_binding::ir::CommandTokens::from_segmented(map, context.config, segment);
        let Some(dialect) = dialect else {
            continue;
        };
        if let Some(entry) = original_forward_method(
            grammar,
            definition,
            &words,
            segment.span.start(),
            dialect,
            source.policy,
            context,
        ) {
            forwards.insert(NameBytes::from(entry.name.bytes()), entry);
        } else if let Some(member) =
            super::source_effective_words(words.words(), Some(dialect), None)
                .first()
                .and_then(|word| word.as_registry_word().literal())
                .and_then(|head| grammar.member(head))
            && grammar.construction_member_effect(member)
                == tcl_registry::definer::MemberConstructionEffect::DeferredInstanceMethod
            && let Some(name) = super::deferred_method::original_member_input(
                &definition.origin,
                &words,
                segment.span.start(),
                1,
                source.policy,
                context.config,
            )
        {
            forwards.remove(&NameBytes::from(name.bytes()));
        }
    }
    Arc::new(forwards)
}
