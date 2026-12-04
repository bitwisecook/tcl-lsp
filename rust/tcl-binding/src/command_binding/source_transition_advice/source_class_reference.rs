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

//! Original class-reference operands retain producer and consumer separately.

use super::{
    AdviceCell, AdviceGraph, AdviceInvocationContext, OriginalSourceClassDeclaration,
    OriginalSourceCommandTransitionAdvice, OriginalSourceTransitionAdviceTape,
    SourceCommandTransitionObligation, source_procedure::OriginalSourceProcedureBody,
};
use crate::signature_scan::scope::SignatureSourceNameInput;
use std::sync::Arc;
use tcl_core_types::ByteNamespacePath;
use tcl_lexer::{LexerConfig, SourceImage};
use tcl_registry::model::ContextRegistry;

/// Readonly original class-reference syntax, without a class object or relation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalSourceClassReference {
    consumer: Arc<OriginalSourceCommandTransitionAdvice>,
    input: SignatureSourceNameInput,
    class: Arc<OriginalSourceClassDeclaration>,
    procedure: Option<Arc<OriginalSourceProcedureBody>>,
    producer_namespace: ByteNamespacePath,
    obligations: Vec<SourceCommandTransitionObligation>,
}
impl OriginalSourceClassReference {
    /// Actual command whose authored source layout selects this reference.
    #[must_use]
    pub fn consumer(&self) -> &OriginalSourceCommandTransitionAdvice {
        &self.consumer
    }
    /// Original readonly list child; no synthetic complete naming word is issued.
    #[must_use]
    pub const fn name_input(&self) -> &SignatureSourceNameInput {
        &self.input
    }
    /// Conditional current source class selected independently of reporting maps.
    #[must_use]
    pub fn class_declaration(&self) -> &OriginalSourceClassDeclaration {
        &self.class
    }
    /// Original procedure producer, distinct from a later adopting factory.
    #[must_use]
    pub fn procedure_declaration(&self) -> Option<&OriginalSourceCommandTransitionAdvice> {
        Some(&self.procedure.as_ref()?.declaration)
    }
    /// Whole original procedure naming operand, when it produced this child.
    #[must_use]
    pub fn procedure_name_input(&self) -> Option<&super::SourceAdviceNameInput> {
        Some(&self.procedure.as_ref()?.name)
    }
    /// Canonical original procedure producer, independently of the later factory.
    #[must_use]
    pub fn source_procedure<'a>(
        &self,
        analysis: &'a dyn crate::command_binding::BodyReport,
    ) -> Option<
        &'a crate::signature_scan::original_name::SourceDeclarationMetadata<
            crate::declarations::ProcDef,
        >,
    > {
        let input = analysis.resolved_input()?;
        let original = self.procedure_name_input()?.original_word()?;
        self.matches_source_context(
            original.image(),
            input.lexer_config(),
            &input.context_registry(),
        )
        .then_some(())?;
        self.procedure.as_ref()?.source_procedure(analysis)
    }
    /// Producer naming scope; a later factory cannot replace this source context.
    #[must_use]
    pub const fn producer_namespace(&self) -> &ByteNamespacePath {
        &self.producer_namespace
    }
    /// Source applicability, unknown mutations and original factory remain explicit.
    #[must_use]
    pub fn obligations(&self) -> &[SourceCommandTransitionObligation] {
        &self.obligations
    }
    /// Complete original images/configurations and selected schemas must agree.
    #[must_use]
    pub fn matches_source_context(
        &self,
        image: &SourceImage,
        config: LexerConfig,
        context: &ContextRegistry,
    ) -> bool {
        self.consumer.matches_source(image, config)
            && self.consumer.matches_context(context)
            && self.class.factory().matches_source(image, config)
            && self.class.factory().matches_context(context)
            && (self.input.original_word_key().is_some_and(|key| {
                key.original_word().image() == image && key.original_word().config() == config
            }) || self
                .input
                .original_static_list_container()
                .is_some_and(|container| {
                    container.parent_word().image() == image
                        && container.parent_word().config() == config
                }))
            && self.procedure.as_ref().is_none_or(|procedure| {
                procedure.declaration.matches_source(image, config)
                    && procedure.declaration.matches_context(context)
            })
    }
}
impl OriginalSourceTransitionAdviceTape {
    pub(crate) fn class_reference(
        &self,
        offset: u32,
        input: &SignatureSourceNameInput,
    ) -> Option<&OriginalSourceClassReference> {
        let (_, receipt) = self
            .class_references
            .get(&offset)?
            .iter()
            .find(|(owned, _)| owned == input)?;
        receipt.as_ref()
    }
    pub(super) fn merge_class_reference(
        &mut self,
        offset: u32,
        input: SignatureSourceNameInput,
        receipt: Option<OriginalSourceClassReference>,
    ) {
        let row = self.class_references.entry(offset).or_default();
        if let Some((_, old)) = row.iter_mut().find(|(owned, _)| owned == &input) {
            if old != &receipt {
                *old = None;
            }
        } else {
            row.push((input, receipt));
        }
    }
    pub(super) fn retain_class_reference(&mut self, receipt: OriginalSourceClassReference) {
        self.merge_class_reference(
            receipt.consumer.site().offset,
            receipt.input.clone(),
            Some(receipt),
        );
    }
}
impl AdviceGraph {
    fn source_reference_class(
        &self,
        input: &SignatureSourceNameInput,
    ) -> Option<Arc<OriginalSourceClassDeclaration>> {
        (self.policy.native()? == input.policy()).then_some(())?;
        let key = self.selected_head_key(input.bytes())?;
        // A command alias is callable syntax, not the class object held by a
        // readonly class-name operand. Only genuine source-class cells join.
        match self.cells.get(&key)? {
            AdviceCell::SourceClass(class) => Some(Arc::clone(class)),
            _ => None,
        }
    }
}
impl AdviceInvocationContext<'_> {
    pub(super) fn retain_source_class_operand_references(
        &self,
        tape: &mut OriginalSourceTransitionAdviceTape,
        graph: &AdviceGraph,
        class: Option<&Arc<OriginalSourceClassDeclaration>>,
        procedure: Option<&Arc<OriginalSourceProcedureBody>>,
    ) {
        // naming.source.original-class-reference
        // docs/design/analysis/name-resolution-proofs/source-original-class-reference.md
        if let Some(class) = class {
            self.retain_source_base_class_references(tape, graph, class);
        }
        if let Some(procedure) = procedure
            && let Some(input) = two_word_procedure_class(procedure)
            && let Some(class) = graph.source_reference_class(&input)
            && class
                .grammar(self.context)
                .is_some_and(|grammar| grammar.profile.members_are_two_word_commands())
        {
            let receipt = Self::source_class_reference(
                graph,
                Arc::clone(&procedure.declaration),
                input,
                class,
                Some(Arc::clone(procedure)),
            );
            tape.retain_class_reference(receipt);
        }
    }
    fn retain_source_base_class_references(
        &self,
        tape: &mut OriginalSourceTransitionAdviceTape,
        graph: &AdviceGraph,
        class: &Arc<OriginalSourceClassDeclaration>,
    ) {
        let Some(grammar) = class.grammar(self.context) else {
            return;
        };
        let factory = class.factory();
        let Some(at) = grammar.source_base_class_list_argument(factory.arguments.len()) else {
            return;
        };
        let Some(elements) = factory
            .arguments
            .get(at)
            .and_then(|word| word.input.as_ref())
            .and_then(super::SourceAdviceNameInput::native_input)
            .and_then(SignatureSourceNameInput::original_list_elements)
        else {
            return;
        };
        for input in elements {
            if let Some(base) = graph.source_reference_class(&input) {
                let receipt = Self::source_class_reference(
                    graph,
                    Arc::new(factory.clone()),
                    input,
                    base,
                    None,
                );
                tape.retain_class_reference(receipt);
            }
        }
    }
    fn install_source_two_word_factory_initialisers(
        &self,
        graph: &mut AdviceGraph,
        class: Option<&Arc<OriginalSourceClassDeclaration>>,
    ) {
        // naming.class.jim-source-factory-initialiser-replacement
        // docs/design/analysis/name-resolution-proofs/class-jim-source-factory-initialiser-replacement.md
        let Some(class) = class else {
            return;
        };
        let Some(grammar) = class.grammar(self.context) else {
            return;
        };
        let Some(initialisers) =
            grammar.source_two_word_factory_initialisers(class.factory().dialect())
        else {
            return;
        };
        let base_count =
            match grammar.source_base_class_list_argument(class.factory().arguments.len()) {
                None => Some(0),
                Some(at) => class
                    .factory()
                    .arguments
                    .get(at)
                    .and_then(|word| word.input.as_ref())
                    .and_then(super::SourceAdviceNameInput::native_input)
                    .and_then(SignatureSourceNameInput::original_list_elements)
                    .map(|elements| elements.len()),
            };
        let Some(policy) = graph.policy.native() else {
            return;
        };
        for initialiser in initialisers {
            if initialiser.presence.replaces_source_slot(base_count) == Some(false) {
                continue;
            }
            let Some(context) = graph.native_source_context() else {
                return;
            };
            if let Ok(slot) = policy.recipe().jim_two_word_member_publication_slot(
                context,
                class.name_input().bytes(),
                initialiser.name.as_bytes(),
                initialiser.publication,
            ) {
                // Unknown BASES also withdraws the earlier source header;
                // this barrier never claims that the factory actually ran.
                graph.cells.insert(slot, AdviceCell::Shadowed);
            }
        }
    }

    pub(super) fn retain_source_class_adoptions(
        &self,
        tape: &mut OriginalSourceTransitionAdviceTape,
        graph: &mut AdviceGraph,
        class: Option<&Arc<OriginalSourceClassDeclaration>>,
    ) {
        self.install_source_two_word_factory_initialisers(graph, class);
        let Some(class) = class else {
            return;
        };
        if !class
            .grammar(self.context)
            .is_some_and(|grammar| grammar.profile.members_are_two_word_commands())
        {
            return;
        }
        for cell in graph.cells.values() {
            let AdviceCell::SourceProcedure(procedure) = cell else {
                continue;
            };
            let Some(input) = two_word_procedure_class(procedure) else {
                continue;
            };
            let Some(original_slot) = super::lookup_key(&graph.policy, procedure.name.bytes())
            else {
                continue;
            };
            if original_slot != procedure.slot {
                continue;
            }
            let Some(key) = super::lookup_key(&graph.policy, input.bytes()) else {
                continue;
            };
            if key != *class.source_slot() {
                continue;
            }
            let receipt = Self::source_class_reference(
                graph,
                Arc::new(class.factory().clone()),
                input,
                Arc::clone(class),
                Some(Arc::clone(procedure)),
            );
            tape.retain_class_reference(receipt);
        }
    }
    pub(super) fn source_class_reference(
        graph: &AdviceGraph,
        consumer: Arc<OriginalSourceCommandTransitionAdvice>,
        input: SignatureSourceNameInput,
        class: Arc<OriginalSourceClassDeclaration>,
        procedure: Option<Arc<OriginalSourceProcedureBody>>,
    ) -> OriginalSourceClassReference {
        let producer_namespace = procedure.as_ref().map_or_else(
            || {
                graph
                    .procedure_namespace
                    .clone()
                    .unwrap_or_else(ByteNamespacePath::root)
            },
            |procedure| procedure.declaration_namespace.clone(),
        );
        let mut obligations = consumer.obligations.clone();
        for obligation in class.factory().obligations().iter().chain(
            procedure
                .iter()
                .flat_map(|procedure| procedure.declaration.obligations()),
        ) {
            if !obligations.contains(obligation) {
                obligations.push(obligation.clone());
            }
        }
        OriginalSourceClassReference {
            consumer,
            input,
            class,
            procedure,
            producer_namespace,
            obligations,
        }
    }
}
fn two_word_procedure_class(
    procedure: &OriginalSourceProcedureBody,
) -> Option<SignatureSourceNameInput> {
    let elements = procedure.name.native_input()?.original_list_elements()?;
    (elements.len() == 2).then(|| elements[0].clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_class_factory_initialiser_alias_namespace_scope_stays_separate_from_table_key() {
        // naming.source.original-class-reference
        // docs/design/analysis/name-resolution-proofs/source-original-class-reference.md
        // Pure naming-owner scope coverage; no native namespace execution claim.
        let jim = tcl_syntax::naming::NativeNameProtocol::Jim084;
        let namespace = ByteNamespacePath::from_segments(["n"]);
        let context = tcl_syntax::naming::NativeNameContext::with_jim_namespace(&namespace, b"n");
        let alias = jim
            .jim_two_word_member_publication_slot(
                context,
                b"C",
                b"constructor",
                tcl_syntax::naming::NativeNamePurpose::AliasPublication,
            )
            .unwrap();
        let procedure = jim
            .jim_two_word_member_publication_slot(
                context,
                b"C",
                b"get",
                tcl_syntax::naming::NativeNamePurpose::CommandPublication,
            )
            .unwrap();
        assert_eq!(alias.simple.as_bytes(), b"C constructor");
        assert_eq!(procedure.simple.as_bytes(), b"n::C get");
    }
}
