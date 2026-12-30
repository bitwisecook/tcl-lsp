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

//! Conditional original `TclOO` link descriptions and their member declarations.

use super::{AnalysisResult, Scope};
use tcl_binding::declarations::{ClassDef, OriginalSourceMethodMetadata};
use tcl_binding::{
    registry_invocation::source_structure::{OriginalRegistryWords, source_registry_words_at},
    signature_scan::{
        original_name::{OriginalSourceNamePurpose, SourceDeclarationMetadata},
        scope::SignatureSourceNameInput,
    },
};
use tcl_lexer::{NativeWord, SourceImage, Span};
use tcl_model::class_members::MemberSide;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_syntax::{
    naming::{native_oo_link_alias_geometry, native_oo_link_call_geometry},
    word_rules::WordValueRules,
};

/// Original alias and target fields under an authentic selected link schema.
/// This is conditional source advice, without an entered receiver or alias.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalSourceLinkedMember {
    class: SourceDeclarationMetadata<ClassDef>,
    target: OriginalSourceMethodMetadata,
    invocation: OriginalRegistryWords,
    alias: SignatureSourceNameInput,
    target_input: SignatureSourceNameInput,
    target_span: Option<Span>,
    coupled: bool,
    receiver_side: MemberSide,
}

impl OriginalSourceLinkedMember {
    /// Genuine source class publication owning the original member table.
    #[must_use]
    pub const fn class_declaration(&self) -> &SourceDeclarationMetadata<ClassDef> {
        &self.class
    }
    /// Exact current source member; its name is literal method data.
    #[must_use]
    pub const fn target(&self) -> &OriginalSourceMethodMetadata {
        &self.target
    }
    /// Selected original helper invocation and all retained source obligations.
    #[must_use]
    pub const fn original_invocation(&self) -> &OriginalRegistryWords {
        &self.invocation
    }
    /// Alias and target share one original list field only in the one-element form.
    #[must_use]
    pub const fn has_coupled_name(&self) -> bool {
        self.coupled
    }
    /// Readonly source extent of the target; it alone is not replacement permission.
    #[must_use]
    pub const fn target_source_span(&self) -> Option<Span> {
        self.target_span
    }
    /// A current static list field whose literal bytes survive a safe-name
    /// replacement. Decoded or evaluated containers supply no editable span.
    #[must_use]
    pub fn editable_target_span(&self, source: &str) -> Option<Span> {
        let span = self.target_span?;
        let container = self.target_input.original_static_list_container()?;
        let parent = container.parent_word();
        let image = SourceImage::document(source);
        (parent.image() == &image
            && self.invocation.matches_source(&image, parent.config())
            && source.as_bytes().get(span.as_range()) == Some(self.target_input.bytes()))
        .then_some(span)
    }
    /// Original target field, retaining static list ancestry for edit validation.
    #[must_use]
    pub const fn target_input(&self) -> &SignatureSourceNameInput {
        &self.target_input
    }
    /// Original alias field; command publication and method data stay separate.
    #[must_use]
    pub const fn alias_input(&self) -> &SignatureSourceNameInput {
        &self.alias
    }
}

fn scope_owner<'a>(
    scope: &'a Scope,
    analysis: &'a AnalysisResult,
    image: &SourceImage,
) -> Option<(
    &'a SourceDeclarationMetadata<ClassDef>,
    &'a NativeWord,
    &'a ResolvedAnalysisInput,
    MemberSide,
)> {
    if let Some(context) = &scope.original_member_context {
        if !context.matches_source(image, context.resolved_input().lexer_config()) {
            return None;
        }
        return Some((
            context.source_class(analysis)?,
            context.body_word(),
            context.resolved_input(),
            context.side(),
        ));
    }
    let context = scope.original_receiver_body_declaration.as_ref()?;
    let input = analysis.resolved_input.as_ref()?;
    if !context.matches_source(image, input) {
        return None;
    }
    let mut classes = analysis.original_class_declarations().filter(|class| {
        class
            .metadata()
            .original_members
            .declarations()
            .any(|method| method == context.method())
    });
    let class = classes.next()?;
    if classes.next().is_some() {
        return None;
    }
    Some((
        class,
        context.body_word(),
        context.resolved_input(),
        context.side(),
    ))
}

fn original_body_commands(
    body: &NativeWord,
    input: &ResolvedAnalysisInput,
) -> Option<Vec<tcl_lexer::NativeScriptCommandWords>> {
    let root = body.content_span().ok()?;
    let mut pending = vec![root];
    let mut visited = std::collections::HashSet::new();
    let mut commands = Vec::new();
    while let Some(region) = pending.pop() {
        if !visited.insert(region) {
            continue;
        }
        if region.start() < root.start() || region.end() > root.end() {
            return None;
        }
        let plan = tcl_lexer::native_script_words_in_with_purpose(
            body.image().clone(),
            region,
            input.lexer_config(),
            tcl_lexer::SourceSegmentationPurpose::NestedScript,
        )
        .ok()?;
        if plan.fatal_tail.is_some() {
            return None;
        }
        for command in plan.commands {
            for word in &command.words {
                for part in word.executable_parts().all_parts() {
                    if let tcl_lexer::ExecutablePart::Command { body } = part.part {
                        pending.push(body);
                    }
                }
            }
            commands.push(command);
        }
    }
    Some(commands)
}

fn scope_links(
    scope: &Scope,
    analysis: &AnalysisResult,
    source: &str,
) -> Option<Vec<OriginalSourceLinkedMember>> {
    let image = SourceImage::document(source);
    let Some((class, body, input, side)) = scope_owner(scope, analysis, &image) else {
        return Some(Vec::new());
    };
    let Some(publication) = class.metadata().source_name.as_ref() else {
        return Some(Vec::new());
    };
    let commands = original_body_commands(body, input)?;
    let registry = input.context_registry();
    let mut links = Vec::new();
    for command in commands {
        let head = command.words.first()?;
        let Some(invocation) = source_registry_words_at(source, analysis, head.span().start())
        else {
            continue;
        };
        if invocation.with_source_schema(&registry, |schema| {
            schema
                .semantics
                .traits
                .contains(tcl_registry::Traits::TCLOO_BINDS_METHOD_ALIAS)
        }) != Some(true)
        {
            continue;
        }
        for index in 0..invocation.arguments().len() {
            let parent = invocation.original_argument_value_input(index)?;
            let fields = parent.original_list_elements_with_source_spans()?;
            let (alias, target, coupled) = match fields.as_slice() {
                [one] => (one, one, true),
                [alias, target] => (alias, target, false),
                _ => return None,
            };
            if alias.0.policy() != publication.policy()
                || native_oo_link_alias_geometry(alias.0.policy().recipe(), alias.0.bytes())
                    .is_none()
            {
                return None;
            }
            let method = class
                .metadata()
                .original_members
                .method_for_input(side, &target.0)?;
            let method = if side == MemberSide::Instance && method.native_class_delegate() {
                let delegated = class
                    .metadata()
                    .original_members
                    .method_for_input(MemberSide::ClassObject, &target.0)?;
                if !delegated.native_class_delegate()
                    || delegated.declaration() != method.declaration()
                    || delegated.parameters_word() != method.parameters_word()
                    || delegated.body_word() != method.body_word()
                {
                    return None;
                }
                delegated
            } else {
                method
            };
            links.push(OriginalSourceLinkedMember {
                class: class.clone(),
                target: method,
                invocation: invocation.clone(),
                alias: alias.0.clone(),
                target_input: target.0.clone(),
                target_span: target.1,
                coupled,
                receiver_side: side,
            });
        }
    }
    Some(links)
}

/// Original link descriptions for one actual class declaration. Unknown list
/// values poison the class's source alias advice instead of donating absence.
#[must_use]
pub fn original_source_linked_members_for_class(
    analysis: &AnalysisResult,
    source: &str,
    class: &SourceDeclarationMetadata<ClassDef>,
) -> Option<Vec<OriginalSourceLinkedMember>> {
    fn visit(
        scope: &Scope,
        analysis: &AnalysisResult,
        source: &str,
        class: &SourceDeclarationMetadata<ClassDef>,
        output: &mut Vec<OriginalSourceLinkedMember>,
    ) -> Option<()> {
        if let Some((owner, _, _, _)) = scope_owner(scope, analysis, &SourceImage::document(source))
            && owner.name() == class.name()
        {
            output.extend(scope_links(scope, analysis, source)?);
        }
        for child in &scope.children {
            visit(child, analysis, source, class, output)?;
        }
        Some(())
    }
    if !analysis
        .original_class_declarations()
        .any(|current| current == class)
    {
        return None;
    }
    let mut output = Vec::new();
    visit(&analysis.global_scope, analysis, source, class, &mut output)?;
    Some(output)
}

/// Select only an original command head in a genuine member body. Ambiguous
/// source aliases decline; literal operands and reporting maps cannot select.
#[must_use]
pub fn original_source_linked_member_at(
    analysis: &AnalysisResult,
    source: &str,
    cursor: u32,
) -> Option<OriginalSourceLinkedMember> {
    fn scope_at(scope: &Scope, cursor: u32) -> &Scope {
        scope
            .children
            .iter()
            .find(|child| {
                child
                    .body_span
                    .is_some_and(|span| span.start() <= cursor && cursor < span.end())
            })
            .map_or(scope, |child| scope_at(child, cursor))
    }
    let scope = scope_at(&analysis.global_scope, cursor);
    let image = SourceImage::document(source);
    let (class, body, input, side) = scope_owner(scope, analysis, &image)?;
    let publication = class.metadata().source_name.as_ref()?;
    let command = original_body_commands(body, input)?
        .into_iter()
        .find(|command| {
            command
                .words
                .first()
                .is_some_and(|head| head.span().start() <= cursor && cursor < head.span().end())
        })?;
    let words = command.words;
    let key = OriginalSourceNamePurpose::for_analysis_input(input, None, publication.policy())
        .key(
            words.first()?,
            WordValueRules::from_config(&input.lexer_config()),
        )?;
    let called = native_oo_link_call_geometry(publication.policy().recipe(), key.bytes())?;
    let mut candidates = original_source_linked_members_for_class(analysis, source, class)?
        .into_iter()
        .filter(|link| {
            link.class.name() == class.name()
                && link.receiver_side == side
                && native_oo_link_alias_geometry(link.alias.policy().recipe(), link.alias.bytes())
                    == Some(called.clone())
        });
    let selected = candidates.next()?;
    for candidate in candidates {
        if candidate.target != selected.target
            || candidate.coupled != selected.coupled
            || candidate.target_input != selected.target_input
        {
            return None;
        }
    }
    Some(selected)
}

/// Editable original link targets and coupled calls for one actual member.
/// Unknown list ancestry or a publication that changes the call spelling
/// declines the complete edit set rather than returning partial references.
#[must_use]
pub fn original_source_linked_member_reference_spans(
    analysis: &AnalysisResult,
    source: &str,
    class: &ClassDef,
    method: &tcl_binding::declarations::MethodDef,
    side: MemberSide,
) -> Option<Vec<Span>> {
    fn visit(
        scope: &Scope,
        analysis: &AnalysisResult,
        source: &str,
        class: &SourceDeclarationMetadata<ClassDef>,
        member: &OriginalSourceMethodMetadata,
        spans: &mut Vec<Span>,
    ) -> Option<()> {
        if let Some((owner, body, input, _side)) =
            scope_owner(scope, analysis, &SourceImage::document(source))
            && owner.name() == class.name()
        {
            for command in original_body_commands(body, input)? {
                let head = command.words.first()?;
                let Some(link) =
                    original_source_linked_member_at(analysis, source, head.span().start())
                else {
                    continue;
                };
                if link.target != *member || !link.coupled {
                    continue;
                }
                let key =
                    OriginalSourceNamePurpose::for_analysis_input(input, None, link.alias.policy())
                        .key(head, WordValueRules::from_config(&input.lexer_config()))?;
                let span = head.content_span().ok()?;
                if key.bytes() != link.alias.bytes()
                    || source.as_bytes().get(span.as_range()) != Some(key.bytes())
                {
                    return None;
                }
                spans.push(span);
            }
        }
        for child in &scope.children {
            visit(child, analysis, source, class, member, spans)?;
        }
        Some(())
    }
    let Some(publication) = class.source_name.as_ref() else {
        return Some(Vec::new());
    };
    if publication.publication()
        != tcl_binding::signature_scan::scope::SourceCommandPublication::TclOoObject
    {
        return Some(Vec::new());
    }
    let mut classes = analysis.original_class_declarations().filter(|record| {
        record.name() == publication && record.metadata().name_span == class.name_span
    });
    let record = classes.next()?;
    if classes.next().is_some() {
        return None;
    }
    // `renamemethod old new` gives `new` no declaration that a link could be
    // compared with, so only a class without links answers for it.
    if class
        .renamed_members
        .iter()
        .any(|moved| moved.side == side && moved.destination_span == method.name_span)
    {
        return original_source_linked_members_for_class(analysis, source, record)?
            .is_empty()
            .then(Vec::new);
    }
    let mut members = record
        .metadata()
        .original_members
        .methods(side)?
        .into_iter()
        .filter(|member| {
            member.metadata().name_span == method.name_span
                && member.metadata().body_span == method.body_span
        });
    let member = members.next()?;
    if members.next().is_some() {
        return None;
    }
    let links = original_source_linked_members_for_class(analysis, source, record)?;
    let mut spans = Vec::new();
    for link in links.iter().filter(|link| link.target == member) {
        spans.push(link.editable_target_span(source)?);
        if link.coupled
            && native_oo_link_alias_geometry(link.alias.policy().recipe(), link.alias.bytes())
                != native_oo_link_call_geometry(link.alias.policy().recipe(), link.alias.bytes())
        {
            return None;
        }
    }
    visit(
        &analysis.global_scope,
        analysis,
        source,
        record,
        &member,
        &mut spans,
    )?;
    spans.sort_by_key(|span| (span.start(), span.end()));
    spans.dedup();
    Some(spans)
}
