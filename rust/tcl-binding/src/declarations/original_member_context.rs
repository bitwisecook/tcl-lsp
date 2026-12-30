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

//! Readonly lexical member identity, separately from entered receiver frames.

use super::{ClassDef, OriginalSourceMethodMetadata, OriginalSourceSpecialMemberMetadata};
use crate::command_binding::BodyReport;
use crate::signature_scan::original_name::SourceDeclarationMetadata;
use crate::signature_scan::scope::{
    SignatureSourceCommand, SignatureSourceLookup, SourceCommandPublication,
};
use tcl_lexer::{LexerConfig, NativeWord, SourceImage, Token};
use tcl_model::class_members::MemberSide;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_names::command::CommandAllocationSite;
use tcl_names::namespace::SignatureNamespaceScope;
use tcl_names::word::SignatureSourceNameKey;
use tcl_registry::{
    native_compilation::NativeCompilationGrammar, native_tcloo_compilation::NativeTclOoHelper,
};
use tcl_syntax::{
    naming::{NativeNameProtocol, NativeNameQualification},
    word_rules::WordValueRules,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum ProviderArity {
    Absent,
    Signature(tcl_registry::Arity),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Declaration {
    Method(Box<OriginalSourceMethodMetadata>),
    Special(Box<OriginalSourceSpecialMemberMetadata>),
}

/// Genuine source class publication, canonical member and whole body word.
/// This supplies no installed allocation, entered frame or dispatch receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalLexicalMemberContext {
    class: SignatureSourceCommand,
    declaration: Declaration,
    body: NativeWord,
    input: ResolvedAnalysisInput,
}

impl OriginalLexicalMemberContext {
    #[must_use]
    pub fn from_class_body(
        class: &ClassDef,
        body: &Token,
        parameters: Option<&Token>,
        input: ResolvedAnalysisInput,
        image: &SourceImage,
        config: LexerConfig,
    ) -> Option<Self> {
        Self::from_class_body_for_side(
            class,
            body,
            parameters,
            input,
            image,
            config,
            MemberSide::Instance,
        )
    }

    pub fn from_original_definition_method(
        analysis: &dyn BodyReport,
        class: &ClassDef,
        method: &OriginalSourceMethodMetadata,
    ) -> Option<Self> {
        let methods =
            crate::command_binding::class_metadata::original_definition_members_for_class(
                analysis,
                class,
                method.side(),
            )?;
        methods.contains(method).then_some(())?;
        let input = analysis.resolved_input()?.clone();
        let body = method.body_word()?;
        let mut context = Self::from_class_body_for_side(
            class,
            body.tokens().first()?,
            method.parameters_word()?.tokens().first(),
            input.clone(),
            body.image(),
            input.lexer_config(),
            method.side(),
        )?;
        let Declaration::Method(canonical) = &context.declaration else {
            return None;
        };
        (canonical.declaration() == method.declaration()
            && canonical.parameters_word() == method.parameters_word()
            && canonical.body_word() == method.body_word())
        .then_some(())?;
        context.declaration = Declaration::Method(Box::new(method.clone()));
        Some(context)
    }

    fn from_class_body_for_side(
        class: &ClassDef,
        body: &Token,
        parameters: Option<&Token>,
        input: ResolvedAnalysisInput,
        image: &SourceImage,
        config: LexerConfig,
        side: MemberSide,
    ) -> Option<Self> {
        // naming.tcloo.original-lexical-member-context
        // docs/design/analysis/name-resolution-proofs/tcloo-original-lexical-member-context.md
        let publication = class.source_name.as_ref()?;
        if publication.publication() != SourceCommandPublication::TclOoObject
            || !matches!(publication.policy().recipe(), NativeNameProtocol::C(_))
        {
            return None;
        }
        let matches = |word: &NativeWord, formal: Option<&NativeWord>| {
            word.image() == image
                && word.config() == config
                && word.tokens().contains(body)
                && match (parameters, formal) {
                    (Some(token), Some(word)) => {
                        word.image() == image
                            && word.config() == config
                            && word.tokens().contains(token)
                    }
                    (None, None) => true,
                    _ => false,
                }
        };
        let methods = class
            .original_members
            .declarations()
            .filter(|method| {
                method.side() == side
                    && !method.native_class_delegate()
                    && method.name_purpose()
                        == tcl_registry::definer::DefinitionMemberNamePurpose::TclOoMethod
                    && method.original_name_input().policy() == publication.policy()
                    && method
                        .body_word()
                        .is_some_and(|body| matches(body, method.parameters_word()))
            })
            .map(|method| Declaration::Method(Box::new(method.clone())));
        let special = class
            .original_special_members
            .declarations()
            .filter(|method| {
                side == MemberSide::Instance
                    && method.side() == side
                    && matches(method.body_word(), method.parameters_word())
            })
            .map(|method| Declaration::Special(Box::new(method.clone())));
        let mut selected = methods.chain(special);
        let declaration = selected.next()?;
        if selected.next().is_some() {
            return None;
        }
        let body = match &declaration {
            Declaration::Method(method) => method.body_word()?.clone(),
            Declaration::Special(method) => method.body_word().clone(),
        };
        Some(Self {
            class: publication.clone(),
            declaration,
            body,
            input,
        })
    }

    /// Exact source publication; this is not a current class allocation.
    #[must_use]
    pub const fn class_publication(&self) -> &SignatureSourceCommand {
        &self.class
    }
    /// Canonical ordinary declaration, independently of a later moved route.
    #[must_use]
    pub fn ordinary_method(&self) -> Option<&OriginalSourceMethodMetadata> {
        match &self.declaration {
            Declaration::Method(method) => Some(method),
            Declaration::Special(_) => None,
        }
    }
    /// Canonical constructor/destructor role, without a fabricated member name.
    #[must_use]
    pub fn special_member(&self) -> Option<&OriginalSourceSpecialMemberMetadata> {
        match &self.declaration {
            Declaration::Special(method) => Some(method),
            Declaration::Method(_) => None,
        }
    }
    /// Exact source-only own-table axis, independently of receiver entry.
    #[must_use]
    pub fn side(&self) -> MemberSide {
        match &self.declaration {
            Declaration::Method(method) => method.side(),
            Declaration::Special(method) => method.side(),
        }
    }
    /// Actual declaration worker site, independently of its reporting label.
    #[must_use]
    pub fn declaration_site(&self) -> &CommandAllocationSite {
        match &self.declaration {
            Declaration::Method(method) => method.declaration().site(),
            Declaration::Special(method) => method.site(),
        }
    }
    /// Whole original script role; no body execution follows from retention.
    #[must_use]
    pub const fn body_word(&self) -> &NativeWord {
        &self.body
    }
    /// Complete immutable source configuration and Registry context.
    #[must_use]
    pub const fn resolved_input(&self) -> &ResolvedAnalysisInput {
        &self.input
    }
    /// Exact source/configuration correspondence, without editable geometry.
    #[must_use]
    pub fn matches_source(&self, image: &SourceImage, config: LexerConfig) -> bool {
        self.body_word().image() == image
            && self.body_word().config() == config
            && self.input.lexer_config() == config
    }
    /// Unique retained source class with this canonical declaration. A duplicate
    /// publication or missing declaration declines; runtime ownership is separate.
    #[must_use]
    pub fn source_class<'a>(
        &self,
        analysis: &'a dyn crate::command_binding::BodyReport,
    ) -> Option<&'a SourceDeclarationMetadata<ClassDef>> {
        if analysis.resolved_input() != Some(&self.input) {
            return None;
        }
        let mut records = analysis
            .original_class_declarations()
            .filter(|class| class.name() == &self.class);
        let record = records.next()?;
        if records.next().is_some() {
            return None;
        }
        let declared =
            match &self.declaration {
                Declaration::Method(method) => record
                    .metadata()
                    .original_members
                    .declarations()
                    .any(|candidate| {
                        candidate.declaration() == method.declaration()
                            && candidate.side() == method.side()
                            && candidate.parameters_word() == method.parameters_word()
                            && candidate.body_word() == method.body_word()
                    }),
                Declaration::Special(method) => record
                    .metadata()
                    .original_special_members
                    .declarations()
                    .any(|candidate| {
                        candidate.site() == method.site()
                            && candidate.kind() == method.kind()
                            && candidate.side() == method.side()
                            && candidate.body_word() == method.body_word()
                            && candidate.parameters_word() == method.parameters_word()
                    }),
            };
        declared.then_some(record)
    }
}

/// Exact Registry source helper shape retained with its lexical body owner.
/// A relative `nextto` target is looked up in the global namespace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalLexicalNextCall {
    context: OriginalLexicalMemberContext,
    invocation: crate::registry_invocation::source_structure::OriginalRegistryWords,
    original_words: Vec<NativeWord>,
    target: Option<SignatureSourceLookup>,
}

impl OriginalLexicalNextCall {
    pub fn from_source(
        context: &OriginalLexicalMemberContext,
        analysis: &dyn BodyReport,
        source: &str,
        head: &Token,
    ) -> Option<Self> {
        if !context.matches_source(&SourceImage::document(source), context.input.lexer_config()) {
            return None;
        }
        if analysis.resolved_input() != Some(&context.input) {
            return None;
        }
        let range = context.body_word().content_span().ok()?;
        let body =
            source.get(usize::try_from(range.start()).ok()?..usize::try_from(range.end()).ok()?)?;
        let command = tcl_source::segment::segment_commands_with_offset_and_config(
            body,
            range.start(),
            tcl_lexer::SourceSegmentationPurpose::NestedScript.config(context.input.lexer_config()),
        )
        .into_iter()
        .find(|command| command.argv.first() == Some(head))?;
        let original_tokens = crate::command_binding::ir::CommandTokens::from_segmented(
            &tcl_lexer::SourceMap::new(source),
            context.input.lexer_config(),
            &command,
        );
        let original_words = crate::registry_invocation::original_native_compiler_words(
            &SourceImage::document(source),
            original_tokens.words(),
            head.span.start(),
            context.input.lexer_config(),
        )?;
        let invocation = crate::registry_invocation::source_structure::source_registry_words(
            source, analysis, &command,
        );
        #[cfg(debug_assertions)]
        if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_ORIGINAL_COMMAND_TABLE").is_some() {
            eprintln!(
                "ORIGINAL_LEXICAL_NEXT offset={} vector={} retained_schema={}",
                head.span.start(),
                invocation.is_some(),
                crate::registry_invocation::original_conditional_registry_metadata_in_source(
                    analysis,
                    &SourceImage::document(source),
                    context.input.lexer_config(),
                    head.span.start(),
                )
                .is_some(),
            );
        }
        let invocation = invocation?;
        let registry = context.input.context_registry();
        let helper = invocation.with_source_schema(&registry, |schema| {
            schema.semantics.native_compilation.map(|spec| spec.grammar)
        });
        #[cfg(debug_assertions)]
        if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_ORIGINAL_COMMAND_TABLE").is_some() {
            eprintln!(
                "ORIGINAL_LEXICAL_NEXT offset={} schema={helper:?} arguments={}",
                head.span.start(),
                invocation.arguments().len(),
            );
        }
        let helper = helper?;
        let has_target = match helper? {
            NativeCompilationGrammar::TclOoHelper(NativeTclOoHelper::Next) => false,
            NativeCompilationGrammar::TclOoHelper(NativeTclOoHelper::NextTo) => true,
            _ => return None,
        };
        let target = if has_target {
            let original = invocation.operands().first()?.as_ref()?.input()?;
            let mut namespace = context.class.body_scope()?;
            let projection = original
                .policy()
                .recipe()
                .command_lookup_input(namespace.context()?, original.bytes())
                .ok()?;
            if projection.qualification() != NativeNameQualification::Absolute {
                // A method runs in its object's own namespace, which holds no
                // class of the program, so the global one answers. The word
                // never sees the namespace that the class was written in.
                namespace = SignatureNamespaceScope::root(Some(context.class.policy()));
            }
            Some(SignatureSourceLookup::from_input(namespace, original)?)
        } else {
            None
        };
        Some(Self {
            context: context.clone(),
            invocation,
            original_words,
            target,
        })
    }
    /// Actual selected source form contains an independently retained class operand.
    #[must_use]
    pub const fn has_target_class(&self) -> bool {
        self.target.is_some()
    }
    /// Genuine lexical context; it cannot substitute for an entered receiver.
    #[must_use]
    pub const fn member_context(&self) -> &OriginalLexicalMemberContext {
        &self.context
    }
    /// Whole source invocation and its retained applicability obligations.
    #[must_use]
    pub const fn original_invocation(
        &self,
    ) -> &crate::registry_invocation::source_structure::OriginalRegistryWords {
        &self.invocation
    }

    /// Complete original call geometry, including an expanded trailing word.
    /// Captured operands retain no written call-site word of their own.
    #[must_use]
    pub fn original_words(&self) -> &[NativeWord] {
        &self.original_words
    }

    /// Effective arguments with direct original call-site word ownership.
    /// Captured prefixes and expanded source words require separate recipes.
    #[must_use]
    pub fn original_direct_argument_words(&self) -> Option<Vec<&NativeWord>> {
        (0..self.invocation.arguments().len())
            .map(|argument| {
                let crate::registry_invocation::InvocationWordOrigin::Written(_) =
                    self.invocation.origins().get(argument.checked_add(1)?)?
                else {
                    return None;
                };
                let word = self.invocation.original_argument_word(argument)?;
                (!word.group().expand
                    && self
                        .original_words
                        .iter()
                        .skip(1)
                        .any(|original| original == word))
                .then_some(word)
            })
            .collect()
    }

    /// Argument count from the authentic selected effective vector. A target
    /// class operand is data and excluded only by the retained helper grammar.
    #[must_use]
    pub fn source_argument_count(&self) -> Option<tcl_registry::InvocationArgumentCount> {
        let context = self.context.input.context_registry();
        self.invocation.with_source_schema(&context, |schema| {
            tcl_registry::resolved_invocation::count_invocation_argument_layout(
                tcl_registry::Arity::any(),
                schema.words.arguments(),
                usize::from(self.has_target_class()),
                schema.semantics.options,
            )
        })?
    }

    pub fn source_arity(
        &self,
        analysis: &dyn BodyReport,
        source: &str,
    ) -> Option<tcl_registry::Arity> {
        // naming.tcloo.original-lexical-member-context
        // docs/design/analysis/name-resolution-proofs/tcloo-original-lexical-member-context.md
        if self.context.side() != MemberSide::Instance {
            return None;
        }
        let image = SourceImage::document(source);
        let config = self.context.input.lexer_config();
        if !self.context.matches_source(&image, config)
            || !self.invocation.matches_source(&image, config)
        {
            return None;
        }
        let class = self.context.source_class(analysis)?;
        let order = crate::command_binding::class_metadata::original_instance_metadata_order(
            analysis, class,
        )?;
        let start = self.provider_start(analysis, &order, class)?;
        for provider in order.iter().skip(start) {
            if let ProviderArity::Signature(arity) = self.provider_arity(provider.metadata())? {
                return Some(arity);
            }
        }

        None
    }

    fn provider_start(
        &self,
        analysis: &dyn BodyReport,
        order: &[&SourceDeclarationMetadata<ClassDef>],
        class: &SourceDeclarationMetadata<ClassDef>,
    ) -> Option<usize> {
        let declaring = order
            .iter()
            .position(|provider| provider.declaration_site() == class.declaration_site())?;
        let Some(target) = &self.target else {
            return declaring.checked_add(1);
        };
        let occupied = analysis
            .original_procedure_declarations()
            .map(|record| (record.name(), None));
        let selected = target.first_matching_publications(
            analysis
                .original_class_declarations()
                .map(|record| (record.name(), Some(record.declaration_site())))
                .chain(occupied),
        );
        let [Some(site)] = selected.as_slice() else {
            return None;
        };
        let target = order
            .iter()
            .position(|provider| provider.declaration_site() == *site)?;
        (target > declaring).then_some(target)
    }

    fn provider_arity(&self, provider: &ClassDef) -> Option<ProviderArity> {
        let parameters = match &self.context.declaration {
            Declaration::Method(method) => {
                let methods = provider.original_members.methods(MemberSide::Instance)?;
                let input = method.original_name_input();
                let Some(candidate) = methods.into_iter().find(|candidate| {
                    candidate.original_name_input().policy() == input.policy()
                        && candidate.original_name_input().bytes() == input.bytes()
                }) else {
                    return Some(ProviderArity::Absent);
                };
                if candidate.native_class_delegate()
                    || candidate.name_purpose()
                        != tcl_registry::definer::DefinitionMemberNamePurpose::TclOoMethod
                {
                    return None;
                }
                candidate.parameters_word()?.clone()
            }
            Declaration::Special(method) => {
                let Some(candidate) = provider
                    .original_special_members
                    .declarations()
                    .filter(|candidate| {
                        candidate.side() == MemberSide::Instance
                            && candidate.kind() == method.kind()
                    })
                    .last()
                else {
                    return Some(ProviderArity::Absent);
                };
                if candidate.kind()
                    == tcl_registry::definer::DefinitionSpecialMemberKind::Destructor
                {
                    return Some(ProviderArity::Signature(tcl_registry::Arity::exact(0)));
                }
                candidate.parameters_word()?.clone()
            }
        };
        Some(ProviderArity::Signature(parameter_arity(
            &parameters,
            self.context.class.policy(),
            self.invocation.dialect()?,
        )?))
    }
}

/// The arity a method's formal parameter word declares, under the class's
/// name policy and the invocation dialect.
#[must_use]
pub fn parameter_arity(
    word: &NativeWord,
    policy: tcl_syntax::naming::NamePolicyProtocol,
    dialect: tcl_native_model::InvocationDialect,
) -> Option<tcl_registry::Arity> {
    let key = SignatureSourceNameKey::from_original_native_word(
        word,
        WordValueRules::from_config(&word.config()),
        policy,
    )?;
    let formals = crate::signature_scan::formal_parameters::SignatureSourceFormalParameters::from_original_input(&key, dialect)?;
    crate::signature_scan::arity::arity_from_count_shape(formals.argument_count_shape())
}
