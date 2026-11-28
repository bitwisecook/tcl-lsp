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

//! Conditional Logical workspace candidates retain their actual source occurrence.

use super::{AdviceGraph, AdviceNamingPolicy, OriginalSourceTransitionAdviceTape};
use crate::analyser::ResolvedAnalysisInput;
use crate::command_binding::OriginalDeclaredLogicalBodyContext;
use std::sync::Arc;
use tcl_core_types::ByteCommandSlot;
use tcl_lexer::NativeWord;

#[derive(Debug, Clone, PartialEq, Eq)]
enum LogicalNavigationScope {
    Declared(Arc<OriginalDeclaredLogicalBodyContext>),
    Document(Arc<tcl_names::origin::SourceOriginId>),
}
impl LogicalNavigationScope {
    fn owns_words(&self, original: &[NativeWord], input: &ResolvedAnalysisInput) -> bool {
        match self {
            Self::Declared(scope) => scope.matches_input(input) && scope.owns_words(original),
            Self::Document(origin) => {
                !original.is_empty()
                    && original.iter().all(|word| {
                        word.image() == origin.source_image()
                            && word.config() == input.lexer_config()
                    })
            }
        }
    }
}

/// Exact root-source geometry reborrowed independently of command lookup.
/// Only the whole-source traversal's genuine Document recipe can issue this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OriginalLogicalDocumentWords {
    input: ResolvedAnalysisInput,
    original: Arc<[NativeWord]>,
    origin: Arc<tcl_names::origin::SourceOriginId>,
}
impl OriginalLogicalDocumentWords {
    pub(super) fn matches_source(
        &self,
        image: &tcl_lexer::SourceImage,
        input: &ResolvedAnalysisInput,
        original: &[NativeWord],
    ) -> bool {
        &self.input == input
            && input.has_logical_source_name_context()
            && self.origin.source_image() == image
            && self.original.as_ref() == original
            && LogicalNavigationScope::Document(Arc::clone(&self.origin))
                .owns_words(original, input)
    }
}

/// Original variable geometry retains its source frame independently of head lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OriginalLogicalVariableWords {
    input: ResolvedAnalysisInput,
    original: Arc<[NativeWord]>,
    scope: LogicalNavigationScope,
    earlier_unknown_mutations: bool,
}
impl OriginalLogicalVariableWords {
    fn capture(
        graph: &AdviceGraph,
        original: &[NativeWord],
        scope: LogicalNavigationScope,
    ) -> Option<Self> {
        let AdviceNamingPolicy::Logical(input) = &graph.policy else {
            return None;
        };
        let root = tcl_core_types::ByteNamespacePath::root();
        let namespace = match &scope {
            LogicalNavigationScope::Document(_) => &root,
            LogicalNavigationScope::Declared(body) => body.namespace_recipe(),
        };
        if original.is_empty()
            || !scope.owns_words(original, input)
            || graph.logical_namespace.as_ref() != Some(namespace)
        {
            return None;
        }
        Some(Self {
            input: input.clone(),
            original: Arc::from(original),
            scope,
            earlier_unknown_mutations: !graph.uncertain_operations.is_empty(),
        })
    }

    fn matches_source(
        &self,
        image: &tcl_lexer::SourceImage,
        input: &ResolvedAnalysisInput,
    ) -> bool {
        &self.input == input
            && input.has_logical_source_name_context()
            && self
                .original
                .iter()
                .all(|word| word.image() == image && word.config() == input.lexer_config())
            && self.scope.owns_words(&self.original, input)
    }

    /// Reborrow common original whole-word/source-frame geometry. No variable
    /// occurrence, naming lookup, entered frame or read capability is issued.
    pub(super) fn matches_original_source_words(
        &self,
        image: &tcl_lexer::SourceImage,
        input: &ResolvedAnalysisInput,
        original: &[NativeWord],
    ) -> bool {
        self.matches_source(image, input) && self.original.as_ref() == original
    }

    /// Positive geometry from this retained whole vector and source scope.
    /// This supplies no handler selection, body entry or complete census.
    pub(super) fn original_word_at_span(
        &self,
        image: &tcl_lexer::SourceImage,
        input: &ResolvedAnalysisInput,
        span: tcl_lexer::Span,
    ) -> Option<(NativeWord, u32)> {
        self.matches_source(image, input).then_some(())?;
        let mut words = self.original.iter().filter(|word| {
            word.span() == span
                || word.content_span().ok() == Some(span)
                || word
                    .tokens()
                    .first()
                    .is_some_and(|token| token.span == span)
        });
        let word = words.next()?;
        words
            .next()
            .is_none()
            .then_some((word.clone(), self.original.first()?.span().start()))
    }

    pub(super) fn document_words(
        &self,
        image: &tcl_lexer::SourceImage,
        input: &ResolvedAnalysisInput,
        original: &[NativeWord],
    ) -> Option<OriginalLogicalDocumentWords> {
        let LogicalNavigationScope::Document(origin) = &self.scope else {
            return None;
        };
        self.matches_source(image, input).then_some(())?;
        let document = OriginalLogicalDocumentWords {
            input: self.input.clone(),
            original: Arc::clone(&self.original),
            origin: Arc::clone(origin),
        };
        document
            .matches_source(image, input, original)
            .then_some(document)
    }

    pub(super) fn variable_source_scope(
        &self,
        span: tcl_lexer::Span,
        name: &crate::signature_scan::scope::SignatureSourceNameInput,
        procedure: Option<Arc<super::OriginalLogicalProcedureBody>>,
    ) -> Option<crate::command_binding::OriginalLogicalVariableScope> {
        match &self.scope {
            LogicalNavigationScope::Document(origin) => {
                crate::command_binding::OriginalLogicalVariableScope::document(
                    &self.input,
                    Arc::clone(origin),
                    Arc::clone(&self.original),
                    self.earlier_unknown_mutations,
                    span,
                    name,
                )
            }
            LogicalNavigationScope::Declared(scope) => {
                crate::command_binding::OriginalLogicalVariableScope::declared(
                    &self.input,
                    Arc::clone(scope),
                    procedure,
                    Arc::clone(&self.original),
                    self.earlier_unknown_mutations,
                    span,
                    name,
                )
            }
        }
    }
}

/// Ordered Logical source coordinates at one authentic original call occurrence.
/// Unavailable actual lookup and unmodelled mutations remain applicability
/// obligations; this is neither an installation nor a resolved call edge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalLogicalCommandCandidates {
    input: ResolvedAnalysisInput,
    original: Arc<[NativeWord]>,
    scope: LogicalNavigationScope,
    candidates: Vec<ByteCommandSlot>,
    earlier_unknown_mutations: bool,
    external_header_candidates: Option<Vec<ByteCommandSlot>>,
}

impl OriginalLogicalCommandCandidates {
    fn capture(
        graph: &AdviceGraph,
        original: &[NativeWord],
        scope: &Arc<OriginalDeclaredLogicalBodyContext>,
    ) -> Option<Self> {
        let AdviceNamingPolicy::Logical(input) = &graph.policy else {
            return None;
        };
        if !scope.matches_input(input)
            || !scope.owns_words(original)
            || graph.logical_namespace.as_ref() != Some(scope.namespace_recipe())
        {
            return None;
        }
        let head = original.first()?;
        if head.group().expand {
            return None;
        }
        let written = tcl_syntax::word_rules::original_static_word_unicode_value(head)?;
        let namespace = scope.namespace_recipe();
        let candidates = logical_coordinates(graph, namespace, &written)?;
        Some(Self {
            input: input.clone(),
            original: Arc::from(original),
            scope: LogicalNavigationScope::Declared(Arc::clone(scope)),
            external_header_candidates: external_header_candidates(graph, &written, &candidates),
            candidates,
            earlier_unknown_mutations: !graph.uncertain_operations.is_empty(),
        })
    }

    fn capture_document(
        graph: &AdviceGraph,
        original: &[NativeWord],
        origin: &Arc<tcl_names::origin::SourceOriginId>,
    ) -> Option<Self> {
        let AdviceNamingPolicy::Logical(input) = &graph.policy else {
            return None;
        };
        let root = tcl_core_types::ByteNamespacePath::root();
        let scope = LogicalNavigationScope::Document(Arc::clone(origin));
        if graph.logical_namespace.as_ref() != Some(&root) || !scope.owns_words(original, input) {
            return None;
        }
        let head = original.first()?;
        if head.group().expand {
            return None;
        }
        let written = tcl_syntax::word_rules::original_static_word_unicode_value(head)?;
        let candidates = logical_coordinates(graph, &root, &written)?;
        Some(Self {
            input: input.clone(),
            original: Arc::from(original),
            scope,
            external_header_candidates: external_header_candidates(graph, &written, &candidates),
            candidates,
            earlier_unknown_mutations: !graph.uncertain_operations.is_empty(),
        })
    }

    /// Genuine whole-document source issuer, only for the separate Document
    /// recipe. Missing here does not imply an absent or entered caller frame.
    #[must_use]
    pub fn original_document_source_origin(&self) -> Option<&tcl_names::origin::SourceOriginId> {
        match &self.scope {
            LogicalNavigationScope::Document(origin) => Some(origin),
            LogicalNavigationScope::Declared(_) => None,
        }
    }

    /// Original declared caller recipe. None here positively denotes this
    /// receipt's separate Document recipe, not absent or unknown scope data.
    /// The complete receipt supplies source ancestry, never an entered frame.
    #[must_use]
    pub fn declared_source_context(&self) -> Option<&OriginalDeclaredLogicalBodyContext> {
        match &self.scope {
            LogicalNavigationScope::Declared(scope) => Some(scope),
            LogicalNavigationScope::Document(_) => None,
        }
    }

    /// Whole original head, independently of reporting labels and diagnostics.
    #[must_use]
    pub fn original_head(&self) -> Option<&NativeWord> {
        self.original.first()
    }

    /// Complete original syntax, without evaluated argv or invocation authority.
    #[must_use]
    pub fn original_words(&self) -> &[NativeWord] {
        &self.original
    }

    /// Original syntactic argv cardinality. Expansion keeps the count unknown;
    /// no successful argument evaluation or runtime argv follows.
    #[must_use]
    pub fn argument_count(&self) -> Option<usize> {
        if self.original.iter().any(|word| word.group().expand) {
            return None;
        }
        self.original.len().checked_sub(1)
    }

    /// Ordered conditional coordinates, without existence or dispatch authority.
    #[must_use]
    pub fn coordinates(&self) -> &[ByteCommandSlot] {
        &self.candidates
    }

    /// Conditional external header coordinates admitted by the source graph.
    /// Selected source occupants are terminal and deleted alternatives cannot
    /// regain a header. Failed lookup representation grants no advice or absence.
    #[must_use]
    pub fn external_header_coordinates(&self) -> Option<&[ByteCommandSlot]> {
        self.external_header_candidates.as_deref()
    }

    /// Whether an earlier unmodelled source operation adds an applicability premise.
    /// Even false grants no workspace loading or actual command lookup.
    #[must_use]
    pub const fn has_earlier_unknown_mutations(&self) -> bool {
        self.earlier_unknown_mutations
    }

    /// Current original argv contains executable or opaque operand effects
    /// before command lookup. This is source applicability, not evaluated data.
    #[must_use]
    pub fn has_lookup_operand_effects(&self) -> bool {
        !super::body_effects::original_operand_effects(&self.original).is_empty()
    }

    /// Same complete Logical source/input and genuine Document or body recipe.
    #[must_use]
    pub fn matches_source(
        &self,
        image: &tcl_lexer::SourceImage,
        input: &ResolvedAnalysisInput,
    ) -> bool {
        &self.input == input
            && input.has_logical_source_name_context()
            && self
                .original
                .iter()
                .all(|word| word.image() == image && word.config() == input.lexer_config())
            && self.scope.owns_words(&self.original, input)
    }

    fn matches_source_recipe(&self, other: &Self) -> bool {
        self.input == other.input
            && self.original == other.original
            && self.scope == other.scope
            && self.candidates == other.candidates
            && self.earlier_unknown_mutations == other.earlier_unknown_mutations
    }

    fn intersect_external_headers(&mut self, other: &Self) {
        match (
            &mut self.external_header_candidates,
            &other.external_header_candidates,
        ) {
            (Some(previous), Some(current)) => {
                previous.retain(|slot| current.contains(slot));
            }
            (previous, None) => *previous = None,
            (None, Some(_)) => {}
        }
    }
}

pub(super) fn external_header_candidates(
    graph: &AdviceGraph,
    written: &[u8],
    candidates: &[ByteCommandSlot],
) -> Option<Vec<ByteCommandSlot>> {
    external_header_candidates_at_selected(graph, &graph.lookup_head_key(written)?, candidates)
}

fn external_header_candidates_at_selected(
    graph: &AdviceGraph,
    selected: &ByteCommandSlot,
    candidates: &[ByteCommandSlot],
) -> Option<Vec<ByteCommandSlot>> {
    if graph.cells.contains_key(selected) {
        return None;
    }
    Some(
        candidates
            .iter()
            .filter(|slot| !graph.cells.contains_key(*slot))
            .cloned()
            .collect(),
    )
}

/// One literal absolute source command coordinate in an authentic original
/// script/member body. No caller namespace is supplied or inferred. This is
/// conditional navigation advice, never installed lookup or method-frame proof.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalLogicalAbsoluteCommandCandidate {
    input: ResolvedAnalysisInput,
    original: Arc<[NativeWord]>,
    body: super::OriginalSourceCatalogueBody,
    coordinates: [ByteCommandSlot; 1],
    earlier_unknown_mutations: bool,
}
impl OriginalLogicalAbsoluteCommandCandidate {
    fn capture(
        graph: &AdviceGraph,
        original: &[NativeWord],
        body: super::OriginalSourceCatalogueBody,
    ) -> Option<Self> {
        let AdviceNamingPolicy::Logical(input) = &graph.policy else {
            return None;
        };
        let head = original.first()?;
        if head.group().expand
            || !body.matches_source(head.image(), input.lexer_config())
            || !body.matches_context(input.borrowed_context_registry())
            || original
                .iter()
                .any(|word| word.image() != head.image() || word.config() != input.lexer_config())
            || head.span().start() < body.content_span().start()
            || original.last()?.span().end() > body.content_span().end()
        {
            return None;
        }
        let written = tcl_syntax::word_rules::original_static_word_unicode_value(head)?;
        if !tcl_syntax::naming::is_absolute_bytes(&written) {
            return None;
        }
        let coordinate = AdviceNamingPolicy::logical_slot(&written)?;
        Some(Self {
            input: input.clone(),
            original: Arc::from(original),
            body,
            coordinates: [coordinate],
            earlier_unknown_mutations: !graph.uncertain_operations.is_empty(),
        })
    }
    /// Complete original vector retained by this genuine body-syntax issuer.
    /// This is source geometry, never a caller namespace or selected target.
    #[must_use]
    pub fn original_words(&self) -> &[NativeWord] {
        &self.original
    }

    /// Actual retained callable member source body, independent of a frame.
    #[must_use]
    pub fn original_member_source_body(
        &self,
    ) -> Option<&crate::registry_invocation::OriginalSourceDefinitionMemberScriptBody> {
        match &self.body {
            super::OriginalSourceCatalogueBody::Member(body) => Some(body),
            _ => None,
        }
    }

    /// The root-independent coordinate of this authentic absolute source head.
    #[must_use]
    pub const fn coordinates(&self) -> &[ByteCommandSlot; 1] {
        &self.coordinates
    }
    /// Earlier unmodelled source effects remain an applicability obligation.
    #[must_use]
    pub const fn has_earlier_unknown_mutations(&self) -> bool {
        self.earlier_unknown_mutations
    }
    /// Current original argv contains executable or opaque operand effects
    /// before command lookup. This is source applicability, not evaluated data.
    #[must_use]
    pub fn has_lookup_operand_effects(&self) -> bool {
        !super::body_effects::original_operand_effects(&self.original).is_empty()
    }

    /// Exact complete input/image/grammar and retained original body purpose.
    #[must_use]
    pub fn matches_source(
        &self,
        image: &tcl_lexer::SourceImage,
        input: &ResolvedAnalysisInput,
    ) -> bool {
        &self.input == input
            && input.has_logical_source_name_context()
            && self.body.matches_source(image, input.lexer_config())
            && self.body.matches_context(input.borrowed_context_registry())
            && self
                .original
                .iter()
                .all(|word| word.image() == image && word.config() == input.lexer_config())
    }
}

impl OriginalSourceTransitionAdviceTape {
    pub(super) fn retain_logical_absolute_navigation(
        &mut self,
        graph: &AdviceGraph,
        original: &[NativeWord],
        body: super::OriginalSourceCatalogueBody,
    ) {
        let Some(head) = original.first() else {
            return;
        };
        super::source_class::merge_receipt(
            &mut self.logical_absolute_navigation,
            head.span().start(),
            OriginalLogicalAbsoluteCommandCandidate::capture(graph, original, body),
        );
    }
    pub(crate) fn logical_absolute_navigation_at(
        &self,
        input: &ResolvedAnalysisInput,
        image: &tcl_lexer::SourceImage,
        offset: u32,
    ) -> Option<OriginalLogicalAbsoluteCommandCandidate> {
        let candidate = self.logical_absolute_navigation.get(&offset)?.as_ref()?;
        (candidate.original.first()?.span().start() == offset
            && candidate.matches_source(image, input))
        .then(|| candidate.clone())
    }
}

pub(super) fn logical_coordinates(
    graph: &AdviceGraph,
    namespace: &tcl_core_types::ByteNamespacePath,
    written: &[u8],
) -> Option<Vec<ByteCommandSlot>> {
    if !tcl_syntax::naming::is_absolute_bytes(written) && graph.unknown_paths.contains(namespace) {
        return None;
    }
    let mut candidates = tcl_syntax::naming::authored_source_command_candidates(
        namespace,
        graph
            .namespace_paths
            .get(namespace)
            .map_or(&[], Vec::as_slice),
        written,
    )?;
    for candidate in &mut candidates {
        let mut seen = Vec::new();
        while let Some(target) = graph.namespace_imports.get(candidate) {
            if seen.contains(candidate) {
                return None;
            }
            seen.push(candidate.clone());
            *candidate = target.clone();
        }
    }
    Some(candidates)
}

/// Conditional callback candidates from an actual selected Registry prefix role.
/// The whole installer, original list field and source frame recipe remain held;
/// these coordinates prove neither callback reach nor an installed procedure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalLogicalCallbackCandidates {
    registration: super::OriginalSourceCommandTransitionAdvice,
    scope: Option<Arc<OriginalDeclaredLogicalBodyContext>>,
    head: tcl_syntax::word_rules::OriginalSourceListElement,
    candidates: Vec<ByteCommandSlot>,
    external_header_candidates: Option<Vec<ByteCommandSlot>>,
    appended: tcl_registry::AppendedArity,
    baked: usize,
    source_procedure: Option<Arc<super::OriginalSourceCommandTransition>>,
    source_class: Option<Arc<super::OriginalSourceClassDeclaration>>,
}

impl OriginalLogicalCallbackCandidates {
    /// Actual same-horizon conditional source header, including known alias/move
    /// selection. This grants no callback execution, future lookup or edit.
    #[must_use]
    pub fn procedure_declaration<'a>(
        &self,
        analysis: &'a crate::analyser::AnalysisResult,
    ) -> Option<&'a crate::analyser::types::LogicalSourceProcedureDeclaration> {
        let input = analysis.resolved_input.as_ref()?;
        let head = self.registration.original_words().first()?;
        self.matches_source(head.image(), input).then_some(())?;
        let current = analysis
            .retained_command_realm()?
            .original_logical_callback_candidates(input, self.registration.site().offset)?;
        current
            .iter()
            .any(|candidate| candidate == self)
            .then_some(())?;
        let definition = self.source_procedure.as_ref()?;
        let mut headers = analysis
            .logical_source_procedure_declarations()
            .filter(|header| header.matches_original_source_transition(analysis, definition));
        let header = headers.next()?;
        headers.next().is_none().then_some(header)
    }

    /// Conditional source class selected at this original registration horizon.
    /// No future callback target, execution or editable identity follows.
    #[must_use]
    pub fn class_declaration<'a>(
        &self,
        analysis: &'a crate::analyser::AnalysisResult,
    ) -> Option<&'a crate::analyser::ClassDef> {
        let input = analysis.resolved_input.as_ref()?;
        self.matches_source(self.registration.original_words().first()?.image(), input)
            .then_some(())?;
        analysis
            .retained_command_realm()?
            .original_logical_callback_candidates(input, self.registration.site().offset)?
            .iter()
            .any(|candidate| candidate == self)
            .then_some(())?;
        self.source_class.as_ref()?.logical_source_class(analysis)
    }

    /// Independent original installer schema and all applicability obligations.
    #[must_use]
    pub const fn registration(&self) -> &super::OriginalSourceCommandTransitionAdvice {
        &self.registration
    }
    /// Exact source list field; cooked values never manufacture a word or range.
    #[must_use]
    pub const fn head(&self) -> &tcl_syntax::word_rules::OriginalSourceListElement {
        &self.head
    }
    /// Ordered conditional source coordinates, without actual lookup authority.
    #[must_use]
    pub fn coordinates(&self) -> &[ByteCommandSlot] {
        &self.candidates
    }
    /// External source headers admitted by the actual callback-scope graph.
    /// Selected source occupants and deleted slots cannot borrow project headers.
    /// This remains conditional registration advice, without callback entry.
    #[must_use]
    pub fn external_header_coordinates(&self) -> Option<&[ByteCommandSlot]> {
        self.external_header_candidates.as_deref()
    }
    /// Original installer operands can affect lookup before registration.
    #[must_use]
    pub fn has_lookup_operand_effects(&self) -> bool {
        !super::body_effects::original_operand_effects(self.registration.original_words())
            .is_empty()
    }
    /// Arguments the selected callback descriptor appends.
    #[must_use]
    pub const fn appended_arity(&self) -> tcl_registry::AppendedArity {
        self.appended
    }
    /// Original static list elements after the callback head.
    #[must_use]
    pub const fn baked_argument_count(&self) -> usize {
        self.baked
    }
    /// Same complete source/input and, where present, genuine declared ancestry.
    #[must_use]
    pub fn matches_source(
        &self,
        image: &tcl_lexer::SourceImage,
        input: &ResolvedAnalysisInput,
    ) -> bool {
        self.registration.logical_source_input() == Some(input)
            && self
                .registration
                .matches_source(image, input.lexer_config())
            && input.has_logical_source_name_context()
            && self.scope.as_ref().is_none_or(|scope| {
                scope.matches_input(input) && scope.owns_words(self.registration.original_words())
            })
    }
}

#[derive(Clone, Copy)]
pub(super) enum LogicalCallbackScope<'a> {
    Document,
    Declared(&'a Arc<OriginalDeclaredLogicalBodyContext>),
    Unavailable,
}

fn is_bounded_single_script_head(
    argument: &NativeWord,
    element_count: usize,
    head_bytes: &[u8],
) -> bool {
    let Some(script) = tcl_syntax::word_rules::original_static_word_source_bytes(argument) else {
        return false;
    };
    element_count == 1
        && script == head_bytes
        && !script.is_empty()
        && script
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(*byte, b'_' | b':'))
}

impl super::AdviceInvocationContext<'_> {
    fn logical_callback_candidate_ordinals(
        schema: &tcl_registry::ResolvedInvocation<'_, '_>,
        arguments: &[super::SourceAdviceWord],
    ) -> Option<Vec<(usize, tcl_registry::AppendedArity, bool)>> {
        if schema.semantics.body_interpreter.resolve_with(|ordinal| {
            std::str::from_utf8(arguments.get(ordinal)?.value.as_deref()?).ok()
        }) != tcl_registry::InterpreterScope::Current
        {
            return None;
        }
        let mut candidates = schema
            .authored_logical_source_command_prefix_arguments()?
            .into_iter()
            .map(|(ordinal, appended)| (ordinal, appended, false))
            .collect::<Vec<_>>();
        // Deferred global scripts are not command-prefix lists. Admit only the
        // independently selected Body role, then validate its exact spelling.
        if let Some(scripts) = schema.authored_logical_source_plain_script_arguments() {
            let (roles, complete) = schema.authored_logical_source_argument_roles();
            if complete {
                for ordinal in scripts {
                    let is_selected_global_body = schema.authored_source_script_timing_at(ordinal)
                        == Some(tcl_registry::ScriptTiming::Deferred)
                        && schema.facts().script_lookup_scope(ordinal)
                            == Some(tcl_registry::ScriptLookupScope::GlobalFrame)
                        && roles.iter().any(|(at, role)| {
                            schema
                                .semantics
                                .argument_offset
                                .checked_add(usize::from(*at))
                                == Some(ordinal)
                                && *role == tcl_registry::ArgRole::Body
                        });
                    if is_selected_global_body
                        && !candidates
                            .iter()
                            .any(|(existing, _, _)| *existing == ordinal)
                    {
                        candidates.push((ordinal, tcl_registry::AppendedArity::Exactly(0), true));
                    }
                }
            }
        }
        Some(candidates)
    }

    fn logical_callback_registration(
        &self,
        input: &ResolvedAnalysisInput,
        invocation: super::AdviceInvocation<'_>,
        graph: &AdviceGraph,
        schema: &tcl_registry::ResolvedInvocation<'_, '_>,
        frame: LogicalCallbackScope<'_>,
    ) -> Option<(
        super::OriginalSourceCommandTransitionAdvice,
        Option<Arc<OriginalDeclaredLogicalBodyContext>>,
    )> {
        let mut registration = self.schema_advice(invocation, graph, schema)?;
        if let LogicalCallbackScope::Declared(declared) = frame {
            if !declared.matches_input(input)
                || !declared.owns_words(invocation.native)
                || graph.logical_namespace.as_ref() != Some(declared.namespace_recipe())
            {
                return None;
            }
            registration.logical_scope = Some(Arc::clone(declared));
        }
        let scope = match frame {
            LogicalCallbackScope::Declared(scope) => Some(Arc::clone(scope)),
            LogicalCallbackScope::Document | LogicalCallbackScope::Unavailable => None,
        };
        Some((registration, scope))
    }

    pub(super) fn retain_logical_callback_candidates(
        &self,
        tape: &mut OriginalSourceTransitionAdviceTape,
        invocation: super::AdviceInvocation<'_>,
        graph: &AdviceGraph,
        schema: &tcl_registry::ResolvedInvocation<'_, '_>,
        frame: LogicalCallbackScope<'_>,
    ) {
        let AdviceNamingPolicy::Logical(input) = self.policy else {
            return;
        };
        let Some(offset) = invocation.native.first().map(|head| head.span().start()) else {
            return;
        };
        let receipt = (|| {
            let candidates =
                Self::logical_callback_candidate_ordinals(schema, invocation.arguments)?;
            let (registration, scope) =
                self.logical_callback_registration(input, invocation, graph, schema, frame)?;
            let mut result = Vec::new();
            for (ordinal, appended, single_script_head) in candidates {
                let argument = invocation.arguments.get(ordinal)?;
                let crate::registry_invocation::InvocationWordOrigin::Written(written) =
                    argument.origin
                else {
                    continue;
                };
                if invocation.native.get(written) != Some(&argument.original)
                    || argument.original.group().expand
                {
                    continue;
                }
                let root = tcl_core_types::ByteNamespacePath::root();
                let namespace = match schema.facts().script_lookup_scope(ordinal) {
                    Some(tcl_registry::ScriptLookupScope::GlobalFrame) => &root,
                    Some(tcl_registry::ScriptLookupScope::InvokingFrame) => match frame {
                        LogicalCallbackScope::Document => &root,
                        LogicalCallbackScope::Declared(scope) => scope.namespace_recipe(),
                        LogicalCallbackScope::Unavailable => continue,
                    },
                    Some(tcl_registry::ScriptLookupScope::TriggerFrame) | None => continue,
                };
                let Some(elements) =
                    tcl_syntax::word_rules::original_static_word_list_elements(&argument.original)
                else {
                    continue;
                };
                let Some(head) = elements.first() else {
                    continue;
                };
                if single_script_head
                    && !is_bounded_single_script_head(
                        &argument.original,
                        elements.len(),
                        head.value().as_bytes(),
                    )
                {
                    continue;
                }
                let Some(candidates) =
                    logical_coordinates(graph, namespace, head.value().as_bytes())
                else {
                    continue;
                };
                result.push(OriginalLogicalCallbackCandidates {
                    registration: registration.clone(),
                    scope: scope.clone(),
                    head: head.clone(),
                    external_header_candidates: graph
                        .lookup_logical_head_key(namespace, head.value().as_bytes())
                        .and_then(|selected| {
                            external_header_candidates_at_selected(graph, &selected, &candidates)
                        }),
                    candidates,
                    appended,
                    baked: elements.len().checked_sub(1)?,
                    source_class: graph
                        .selected_logical_head_key(namespace, head.value().as_bytes())
                        .and_then(|slot| graph.resolve_source_cell_at_slot(slot))
                        .and_then(|selected| match selected.cell {
                            super::AdviceCell::SourceClass(class) => Some(Arc::clone(class)),
                            _ => None,
                        }),
                    source_procedure: graph
                        .selected_logical_head_key(namespace, head.value().as_bytes())
                        .and_then(|slot| graph.resolve_source_cell_at_slot(slot))
                        .and_then(|selected| match selected.cell {
                            super::AdviceCell::LogicalSourceProcedure { definition, .. } => {
                                Some(Arc::clone(definition))
                            }
                            _ => None,
                        }),
                });
            }
            Some((Arc::from(invocation.native), result))
        })();
        super::source_class::merge_receipt(&mut tape.logical_callbacks, offset, receipt);
    }
}

impl OriginalSourceTransitionAdviceTape {
    pub(crate) fn logical_callback_inventory(
        &self,
        input: &ResolvedAnalysisInput,
        image: &tcl_lexer::SourceImage,
    ) -> Vec<OriginalLogicalCallbackCandidates> {
        self.logical_callbacks
            .iter()
            .filter_map(|(offset, receipt)| {
                let (original, candidates) = receipt.as_ref()?;
                (original.first()?.span().start() == *offset).then_some((original, candidates))
            })
            .flat_map(|(original, candidates)| {
                candidates.iter().filter(move |candidate| {
                    candidate.registration.original_words() == original.as_ref()
                        && candidate.matches_source(image, input)
                })
            })
            .cloned()
            .collect()
    }

    pub(crate) fn logical_callbacks_at(
        &self,
        input: &ResolvedAnalysisInput,
        image: &tcl_lexer::SourceImage,
        offset: u32,
    ) -> Option<Vec<OriginalLogicalCallbackCandidates>> {
        let (original, candidates) = self.logical_callbacks.get(&offset)?.as_ref()?;
        if original.first()?.span().start() != offset
            || original
                .iter()
                .any(|word| word.image() != image || word.config() != input.lexer_config())
        {
            return None;
        }
        candidates
            .iter()
            .all(|candidate| {
                candidate.registration.original_words() == original.as_ref()
                    && candidate.matches_source(image, input)
            })
            .then(|| candidates.clone())
    }
}

impl OriginalSourceTransitionAdviceTape {
    pub(super) fn original_logical_source_word_context(
        &self,
        input: &ResolvedAnalysisInput,
        original: &[NativeWord],
    ) -> Option<OriginalLogicalVariableWords> {
        let head = original.first()?;
        let retained = self
            .logical_variable_words
            .get(&head.span().start())?
            .as_ref()?;
        retained
            .matches_original_source_words(head.image(), input, original)
            .then(|| retained.clone())
    }

    pub(super) fn merge_logical_navigation(
        &mut self,
        offset: u32,
        receipt: Option<OriginalLogicalCommandCandidates>,
    ) {
        self.logical_navigation
            .entry(offset)
            .and_modify(|previous| match (previous.as_mut(), receipt.as_ref()) {
                (Some(held), Some(current)) if held.matches_source_recipe(current) => {
                    held.intersect_external_headers(current);
                }
                _ => *previous = None,
            })
            .or_insert(receipt);
    }

    pub(super) fn retain_logical_document_navigation(
        &mut self,
        graph: &AdviceGraph,
        original: &[NativeWord],
        origin: &Arc<tcl_names::origin::SourceOriginId>,
    ) {
        let Some(head) = original.first() else {
            return;
        };
        super::source_class::merge_receipt(
            &mut self.logical_variable_words,
            head.span().start(),
            OriginalLogicalVariableWords::capture(
                graph,
                original,
                LogicalNavigationScope::Document(Arc::clone(origin)),
            ),
        );
        self.merge_logical_navigation(
            head.span().start(),
            OriginalLogicalCommandCandidates::capture_document(graph, original, origin),
        );
    }

    pub(super) fn retain_logical_navigation(
        &mut self,
        graph: &AdviceGraph,
        original: &[NativeWord],
        scope: &Arc<OriginalDeclaredLogicalBodyContext>,
    ) {
        let Some(head) = original.first() else {
            return;
        };
        super::source_class::merge_receipt(
            &mut self.logical_variable_words,
            head.span().start(),
            OriginalLogicalVariableWords::capture(
                graph,
                original,
                LogicalNavigationScope::Declared(Arc::clone(scope)),
            ),
        );
        self.merge_logical_navigation(
            head.span().start(),
            OriginalLogicalCommandCandidates::capture(graph, original, scope),
        );
    }
}

impl OriginalSourceTransitionAdviceTape {
    pub(crate) fn logical_lambda_formal_occurrences(
        &self,
        input: &ResolvedAnalysisInput,
        image: &tcl_lexer::SourceImage,
    ) -> Vec<crate::signature_scan::variable_symbol::SignatureSourceVariableOccurrence> {
        use crate::command_binding::{
            OriginalDeclaredSourceBodyFrame, OriginalLogicalVariableScope,
        };
        use crate::signature_scan::variable_symbol::SignatureSourceVariableOccurrence;
        let mut result = Vec::new();
        for scope in self
            .logical_variable_scopes
            .values()
            .filter_map(Option::as_ref)
        {
            let Some(lambda) = scope.lambda_source() else {
                continue;
            };
            if scope.frame_recipe() != OriginalDeclaredSourceBodyFrame::Lambda
                || !scope.matches_input(input)
                || !Arc::ptr_eq(scope.body_arc(), lambda.body())
                || !lambda.matches_source(image, input)
            {
                continue;
            }
            let Some(formals) = lambda.formal_parameters() else {
                continue;
            };
            for ordinal in 0..formals.parameters().len() {
                let Some(field) = lambda.formal_name_field(input, ordinal) else {
                    continue;
                };
                let Some(formal_scope) =
                    OriginalLogicalVariableScope::lambda_formal(input, Arc::clone(scope), &field)
                else {
                    continue;
                };
                if let Some(occurrence) =
                    SignatureSourceVariableOccurrence::from_logical_lambda_formal(
                        field,
                        formal_scope,
                    )
                {
                    result.push(occurrence);
                }
            }
        }
        result
    }

    pub(crate) fn logical_variable_scope_at(
        &self,
        input: &ResolvedAnalysisInput,
        image: &tcl_lexer::SourceImage,
        span: tcl_lexer::Span,
        name: &crate::signature_scan::scope::SignatureSourceNameInput,
    ) -> Option<crate::command_binding::OriginalLogicalVariableScope> {
        for (&offset, candidate) in self.logical_variable_words.range(..=span.start()).rev() {
            let Some(candidate) = candidate.as_ref() else {
                continue;
            };
            if candidate.original.first()?.span().start() != offset
                || !candidate.matches_source(image, input)
                || !crate::command_binding::OriginalLogicalVariableScope::original_words_match_name(
                    &candidate.original,
                    input,
                    span,
                    name,
                )
            {
                continue;
            }
            let procedure = match &candidate.scope {
                LogicalNavigationScope::Declared(scope)
                    if scope.frame_recipe()
                        == crate::command_binding::OriginalDeclaredSourceBodyFrame::Procedure =>
                {
                    let mut cards = self
                        .logical_procedure_bodies
                        .values()
                        .filter_map(Option::as_ref)
                        .filter(|card| {
                            std::ptr::eq(card.scope().scope_body(), scope.scope_body())
                                && card.scope().scope_name_input().is_some()
                                && card.scope().scope_name_input() == scope.scope_name_input()
                                && card.scope().namespace_recipe() == scope.namespace_recipe()
                                && card.scope().frame_recipe() == scope.frame_recipe()
                                && card.matches_source(image, input)
                        });
                    let card = cards.next()?.clone();
                    if cards.any(|other| other != &card) {
                        return None;
                    }
                    Some(card)
                }
                _ => None,
            };
            return candidate.variable_source_scope(span, name, procedure);
        }
        None
    }

    pub(crate) fn logical_navigation_inventory(
        &self,
        input: &ResolvedAnalysisInput,
        image: &tcl_lexer::SourceImage,
    ) -> Vec<OriginalLogicalCommandCandidates> {
        self.logical_navigation
            .keys()
            .filter_map(|offset| self.logical_navigation_at(input, image, *offset))
            .collect()
    }

    pub(crate) fn logical_navigation_at(
        &self,
        input: &ResolvedAnalysisInput,
        image: &tcl_lexer::SourceImage,
        offset: u32,
    ) -> Option<OriginalLogicalCommandCandidates> {
        let candidate = self.logical_navigation.get(&offset)?.as_ref()?;
        (candidate.original.first()?.span().start() == offset
            && candidate.matches_source(image, input))
        .then(|| candidate.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyser::Analyser;
    use crate::registry_invocation::source_structure::source_logical_command_candidates_at;

    fn query(
        source: &str,
        analysis: &crate::analyser::AnalysisResult,
        needle: &str,
    ) -> Option<OriginalLogicalCommandCandidates> {
        source_logical_command_candidates_at(
            source,
            analysis,
            u32::try_from(source.find(needle)?).ok()?,
        )
    }

    fn logical_variable_analysis(source: &str) -> crate::analyser::AnalysisResult {
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let input = ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry(),
            tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        );
        Analyser::new()
            .with_resolved_input(input)
            .analyse(source, profile.name)
    }

    fn logical_variable_tape(
        analysis: &crate::analyser::AnalysisResult,
    ) -> OriginalSourceTransitionAdviceTape {
        analysis
            .retained_command_realm()
            .unwrap()
            .source_bindings_ref()
            .original_source_transition_advice_tape_for(
                analysis
                    .resolved_input
                    .as_ref()
                    .unwrap()
                    .borrowed_context_registry(),
                super::super::OriginalSourceCataloguePurpose::CompletePrefix,
            )
            .unwrap()
    }

    #[test]
    fn logical_variable_occurrences_survive_unavailable_heads_and_paths() {
        for (source, head, local) in [
            ("$dispatch $value", "$dispatch", false),
            ("{*}$dispatch $value", "{*}$dispatch", false),
            ("proc p {value} {$dispatch $value}", "$dispatch", true),
            ("proc p {value} {{*}$dispatch $value}", "{*}$dispatch", true),
            ("namespace path $paths; helper $value", "helper", false),
            (
                "namespace eval N {namespace path $paths; proc p {value} {helper $value}}",
                "helper",
                true,
            ),
        ] {
            let analysis = logical_variable_analysis(source);
            let input = analysis.resolved_input.as_ref().unwrap();
            let image = tcl_lexer::SourceImage::document(source);
            let offset = u32::try_from(source.rfind("$value").unwrap() + 1).unwrap();
            let read = analysis
                .original_variable_symbol_at_offset(offset)
                .unwrap_or_else(|| panic!("original variable independent of head: {source}"));
            assert_eq!(!read.symbol().is_namespace(), local, "{source}");
            assert!(read.has_source_applicability_obligation());
            assert!(!analysis.original_variable_rename_is_complete(read.symbol()));
            assert!(
                analysis
                    .original_variable_symbol_in_source(&image, input.lexer_config(), offset,)
                    .is_some()
            );
            assert!(query(source, &analysis, head).is_none(), "{source}");
            if local {
                let tape = logical_variable_tape(&analysis);
                let mut cards = tape
                    .logical_procedure_bodies
                    .values()
                    .filter_map(Option::as_ref);
                let card = cards.next().expect("genuine retained procedure body");
                assert!(cards.next().is_none(), "one original procedure in {source}");
                assert!(card.matches_source(&image, input));
                let frame = crate::command_binding::SourceOriginalVariableFrame::from_logical_procedure_source(
                    card, input,
                ).expect("original Logical procedure frame");
                let crate::signature_scan::variable_symbol::SignatureSourceVariableSlot::Local {
                    frame: selected,
                    simple,
                } = read.symbol().slot()
                else {
                    panic!("local occurrence in its actual source frame: {source}");
                };
                assert_eq!(selected, &frame, "{source}");
                assert_eq!(simple.as_bytes(), b"value", "{source}");
            }
        }
    }

    #[test]
    fn logical_variable_scope_receipts_preserve_prior_unknowns_and_withdraw_conflicts() {
        let source = "unknown_command; $dispatch $value";
        let analysis = logical_variable_analysis(source);
        let input = analysis.resolved_input.as_ref().unwrap();
        let image = tcl_lexer::SourceImage::document(source);
        let offset = u32::try_from(source.find("$dispatch").unwrap()).unwrap();
        let read = analysis
            .original_variable_symbol_at_offset(
                u32::try_from(source.find("$value").unwrap() + 1).unwrap(),
            )
            .unwrap();
        let mut tape = logical_variable_tape(&analysis);
        let receipt = tape
            .logical_variable_words
            .get(&offset)
            .unwrap()
            .as_ref()
            .unwrap()
            .clone();
        assert!(receipt.earlier_unknown_mutations);
        let expected = receipt
            .variable_source_scope(read.span(), read.original_name_input(), None)
            .unwrap();
        assert_eq!(
            tape.logical_variable_scope_at(input, &image, read.span(), read.original_name_input(),),
            Some(expected)
        );
        let mut conflicting = receipt;
        conflicting.earlier_unknown_mutations = false;
        let mut other = OriginalSourceTransitionAdviceTape::default();
        other
            .logical_variable_words
            .insert(offset, Some(conflicting));
        tape.extend_inventory(other);
        assert!(
            tape.logical_variable_scope_at(input, &image, read.span(), read.original_name_input(),)
                .is_none()
        );
    }

    #[test]
    fn logical_variable_scope_receipts_require_current_source_input_and_body() {
        let source = "proc p {value} {$dispatch $value}; proc q {value} {$dispatch $value}";
        let analysis = logical_variable_analysis(source);
        let input = analysis.resolved_input.as_ref().unwrap();
        let image = tcl_lexer::SourceImage::document(source);
        let tape = logical_variable_tape(&analysis);
        let read = analysis
            .original_variable_symbol_at_offset(
                u32::try_from(source.find("$value").unwrap() + 1).unwrap(),
            )
            .unwrap();
        assert!(
            tape.logical_variable_scope_at(input, &image, read.span(), read.original_name_input(),)
                .is_some()
        );
        let stale = tcl_lexer::SourceImage::document(&format!("{source} "));
        assert!(
            tape.logical_variable_scope_at(input, &stale, read.span(), read.original_name_input(),)
                .is_none()
        );
        let mut config = input.lexer_config();
        config.strict_quoting = !config.strict_quoting;
        for changed in [
            ResolvedAnalysisInput::new(
                input.analyser_profile(),
                input.unit_profile(),
                input.context_registry(),
                config,
            ),
            ResolvedAnalysisInput::new(
                input.analyser_profile(),
                input.unit_profile(),
                tcl_registry::model::ingress::resolve_environment("tcl8.6")
                    .default_context_registry(),
                input.lexer_config(),
            ),
        ] {
            assert!(
                tape.logical_variable_scope_at(
                    &changed,
                    &image,
                    read.span(),
                    read.original_name_input(),
                )
                .is_none()
            );
        }
        let receipts: Vec<_> = tape
            .logical_variable_words
            .values()
            .filter_map(Option::as_ref)
            .filter(|receipt| {
                receipt
                    .original
                    .first()
                    .is_some_and(|word| word.try_text().ok() == Some("$dispatch"))
            })
            .collect();
        assert_eq!(receipts.len(), 2);
        let LogicalNavigationScope::Declared(wrong) = &receipts[1].scope else {
            panic!("genuine original procedure scope");
        };
        let mut graph = AdviceGraph::new(
            input.borrowed_context_registry(),
            &AdviceNamingPolicy::Logical(input.clone()),
            tcl_native_model::InvocationDialect::of_profile(input.unit_profile()),
        )
        .unwrap();
        graph.logical_namespace = Some(wrong.namespace_recipe().clone());
        assert!(
            OriginalLogicalVariableWords::capture(
                &graph,
                &receipts[0].original,
                LogicalNavigationScope::Declared(Arc::clone(wrong)),
            )
            .is_none()
        );
        let native = Analyser::new().analyse(source, "tcl9.1");
        let native_input = native.resolved_input.as_ref().unwrap();
        assert!(
            native
                .retained_command_realm()
                .unwrap()
                .original_logical_variable_scope_at(
                    native_input,
                    &image,
                    read.span(),
                    read.original_name_input(),
                )
                .is_none()
        );
    }

    #[test]
    fn logical_external_headers_skip_deleted_local_slots_and_refuse_unknown_paths() {
        let source =
            "namespace eval A {proc helper {} {}; rename helper {}; proc caller {} {helper ONE}}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let candidate = query(source, &analysis, "helper ONE").unwrap();
        assert_eq!(candidate.coordinates().len(), 2);
        assert_eq!(
            candidate.external_header_coordinates().unwrap(),
            &[AdviceNamingPolicy::logical_slot(b"::helper").unwrap()]
        );
        assert!(!candidate.has_earlier_unknown_mutations());
        let source = "namespace eval A {namespace path $paths; proc caller {} {helper ONE}}";
        let analysis = Analyser::new().analyse(source, "tcl");
        assert!(query(source, &analysis, "helper ONE").is_none());
    }

    #[test]
    fn logical_occurrence_merge_preserves_geometry_and_intersects_external_headers() {
        let source = "namespace eval A {proc caller {} {helper ONE}}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let candidate = query(source, &analysis, "helper ONE").unwrap();
        let LogicalNavigationScope::Declared(scope) = &candidate.scope else {
            panic!("original declared source scope");
        };
        let mut graph = AdviceGraph::new(
            candidate.input.borrowed_context_registry(),
            &AdviceNamingPolicy::Logical(candidate.input.clone()),
            tcl_native_model::InvocationDialect::of_profile(candidate.input.unit_profile()),
        )
        .unwrap();
        graph.logical_namespace = Some(scope.namespace_recipe().clone());
        let offset = candidate.original_head().unwrap().span().start();
        let image = tcl_lexer::SourceImage::document(source);
        let mut tape = OriginalSourceTransitionAdviceTape::default();
        tape.retain_logical_navigation(&graph, &candidate.original, scope);
        let initial = tape
            .logical_navigation_at(&candidate.input, &image, offset)
            .unwrap();
        assert_eq!(initial.external_header_coordinates().unwrap().len(), 2);

        let local =
            tcl_syntax::naming::authored_source_command_slot(scope.namespace_recipe(), b"helper")
                .unwrap();
        graph.cells.insert(local, super::super::AdviceCell::Deleted);
        let mut alternative = OriginalSourceTransitionAdviceTape::default();
        alternative.retain_logical_navigation(&graph, &candidate.original, scope);
        tape.extend_inventory(alternative);
        let held = tape
            .logical_navigation_at(&candidate.input, &image, offset)
            .unwrap();
        assert_eq!(held.coordinates(), initial.coordinates());
        let root = AdviceNamingPolicy::logical_slot(b"::helper").unwrap();
        assert_eq!(
            held.external_header_coordinates().unwrap(),
            std::slice::from_ref(&root)
        );

        graph.cells.insert(root, super::super::AdviceCell::Deleted);
        tape.retain_logical_navigation(&graph, &candidate.original, scope);
        let held = tape
            .logical_navigation_at(&candidate.input, &image, offset)
            .unwrap();
        assert_eq!(held.coordinates(), initial.coordinates());
        assert!(held.external_header_coordinates().is_none());

        graph.record_uncertainty(&candidate.original);
        tape.retain_logical_navigation(&graph, &candidate.original, scope);
        assert!(
            tape.logical_navigation_at(&candidate.input, &image, offset)
                .is_none()
        );
    }

    #[test]
    fn logical_absolute_method_heads_keep_original_body_purpose_without_a_namespace_recipe() {
        use crate::registry_invocation::source_structure::source_logical_absolute_command_candidate_at;
        let source = "oo::class create C {method m {} {::helper; relative; puts {::inert}}}";
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let context =
            tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
        let input = ResolvedAnalysisInput::new(
            profile,
            profile,
            context,
            tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        );
        let analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, profile.name);
        let offset = u32::try_from(source.find("::helper").unwrap()).unwrap();
        let candidate = source_logical_absolute_command_candidate_at(source, &analysis, offset)
            .expect("literal absolute original member-body command");
        assert_eq!(
            candidate.coordinates()[0],
            AdviceNamingPolicy::logical_slot(b"::helper").unwrap()
        );
        assert!(candidate.matches_source(&tcl_lexer::SourceImage::document(source), &input));
        assert!(
            source_logical_command_candidates_at(source, &analysis, offset).is_none(),
            "absolute syntax grants no unknown method namespace"
        );
        for needle in ["relative", "::inert"] {
            assert!(
                source_logical_absolute_command_candidate_at(
                    source,
                    &analysis,
                    u32::try_from(source.find(needle).unwrap()).unwrap()
                )
                .is_none()
            );
        }
        assert!(
            source_logical_absolute_command_candidate_at(source, &analysis, offset + 1).is_none()
        );
        assert!(
            source_logical_absolute_command_candidate_at(&format!("{source} "), &analysis, offset)
                .is_none()
        );
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        assert!(source_logical_absolute_command_candidate_at(source, &missing, offset).is_none());
        let native = Analyser::new().analyse(source, "tcl8.6");
        assert!(source_logical_absolute_command_candidate_at(source, &native, offset).is_none());
    }
}

/// Exact literal selector following an external class-header source intention.
/// This is a conditional class-object source recipe, never an evaluated receiver
/// or a method-dispatch entry. The indexed provider must retain its own class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicalExternalClassMemberSelector {
    call: OriginalLogicalCommandCandidates,
    name: tcl_core_types::NameBytes,
}

impl OriginalLogicalCommandCandidates {
    /// A genuine complete selector word at the cursor, separate from command
    /// head geometry. Occupied/deleted source heads cannot regain a class card.
    #[must_use]
    pub fn external_class_member_selector_at(
        &self,
        cursor: u32,
    ) -> Option<LogicalExternalClassMemberSelector> {
        (!self.external_header_coordinates()?.is_empty()).then_some(())?;
        let word = self.original_words().get(1)?;
        (!word.group().expand && word.span().start() <= cursor && cursor < word.span().end())
            .then_some(())?;
        let name = tcl_syntax::word_rules::original_static_word_unicode_value(word)?;
        (!name.is_empty() && !name.contains(&0)).then_some(LogicalExternalClassMemberSelector {
            call: self.clone(),
            name: name.into(),
        })
    }
}

impl LogicalExternalClassMemberSelector {
    /// Original complete selector naming data, not a report or runtime method.
    #[must_use]
    pub fn name(&self) -> &[u8] {
        self.name.as_bytes()
    }

    /// Actual retained complete source-call allocation and full input.
    #[must_use]
    pub fn matches_call(&self, call: &OriginalLogicalCommandCandidates) -> bool {
        std::sync::Arc::ptr_eq(&self.call.original, &call.original)
            && self.call.input == call.input
            && self.call.scope == call.scope
    }
}
