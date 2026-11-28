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

//! Conditional project class display from original factories and source slots.

use crate::analyser::{AnalysisResult, ClassDef, ResolvedAnalysisInput};
use crate::command_binding::{
    OriginalSourceClassDeclaration, OriginalSourceClassInstance, SourceAdviceNameInput,
};
use std::sync::Arc;
use tcl_core_types::ByteCommandSlot;
use tcl_lexer::{LexerConfig, NativeWord, SourceImage};
use tcl_registry::model::{ContextRegistry, ResolvedContext};
use tcl_syntax::naming::NamePolicyProtocol;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ProjectClassCell {
    Class(Arc<OriginalSourceClassDeclaration>),
    Instance(Arc<OriginalSourceClassInstance>),
    Blocker,
}

/// Sealed final conditional graph transport, independent of Native publication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OriginalProjectClassCells {
    image: SourceImage,
    config: LexerConfig,
    context: ResolvedContext,
    registry: tcl_registry::RegistrySemanticKey,
    policy: Option<NamePolicyProtocol>,
    input: Option<ResolvedAnalysisInput>,
    cells: Vec<(ByteCommandSlot, ProjectClassCell)>,
    complete: bool,
    /// Every unread operation is a construction of, or a call on, a source
    /// class of this catalogue. Enough for a display label, never for a card.
    labels_complete: bool,
}
impl OriginalProjectClassCells {
    pub(crate) fn has_complete_class_source_coverage(
        &self,
        class: &OriginalSourceClassDeclaration,
    ) -> bool {
        self.complete
            && self.cells.iter().any(|(_, cell)| {
                matches!(cell, ProjectClassCell::Class(current)
                if std::ptr::eq(current.factory(), class.factory()))
            })
    }

    pub(crate) fn new(
        image: SourceImage,
        config: LexerConfig,
        context: &ContextRegistry,
        policy: Option<NamePolicyProtocol>,
        cells: Vec<(ByteCommandSlot, ProjectClassCell)>,
        (complete, labels_complete): (bool, bool),
    ) -> Self {
        Self {
            image,
            config,
            context: context.context().clone(),
            registry: context.commands().snapshot().semantic_key(),
            policy,
            input: None,
            cells,
            complete,
            labels_complete,
        }
    }
    pub(crate) fn with_retained_input(
        &self,
        image: &SourceImage,
        input: &ResolvedAnalysisInput,
    ) -> Option<Self> {
        let context = input.context_registry();
        (image == &self.image
            && input.lexer_config() == self.config
            && context.context() == &self.context
            && context.commands().snapshot().semantic_key() == self.registry
            && input.has_logical_source_name_context() == self.policy.is_none())
        .then_some(())?;
        let mut retained = self.clone();
        retained.input = Some(input.clone());
        Some(retained)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ClassCard {
    factory: OriginalSourceClassDeclaration,
    metadata: ClassDef,
    constructor_body: Option<crate::command_binding::OriginalSourceConstructorBodyCoverage>,
    members: crate::analyser::class_hierarchy::original_metadata::OriginalInstanceClassMetadata,
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct DisplayRow {
    slot: ByteCommandSlot,
    class: Option<ClassCard>,
    instance: Option<Arc<OriginalSourceClassInstance>>,
}

/// Original factories, member owners and conditional named construction.
/// No report map, allocation, entered method or runtime occupation is supplied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalProjectClassCards {
    cells: OriginalProjectClassCells,
    realm: Arc<crate::realm::CommandBindingRealm>,
    rows: Vec<DisplayRow>,
}
impl OriginalProjectClassCards {
    fn matches_declaring_owner(&self) -> bool {
        self.cells.input.as_ref().is_some_and(|input| {
            self.realm.matches_resolved_analysis_input(input)
                && self
                    .realm
                    .matches_original_source_image(&self.cells.image, input.lexer_config())
        })
    }

    /// Readonly final named-instance labels with their actual retained class
    /// metadata. These reports cannot be inverted into receiver/source identity.
    #[must_use]
    pub fn named_instance_display_reports(&self) -> Vec<(String, &ClassDef)> {
        if !self.cells.labels_complete || !self.matches_declaring_owner() {
            return Vec::new();
        }
        self.rows
            .iter()
            .filter_map(|row| {
                let instance = row.instance.as_ref()?;
                (instance.name_input().is_some() && instance.source_slot() == Some(&row.slot))
                    .then_some(())?;
                let class = row.class.as_ref()?;
                let label = if let Some(policy) = self.cells.policy {
                    tcl_syntax::naming::native_command_source_spelling(policy.recipe(), &row.slot)?
                } else {
                    self.cells
                        .input
                        .as_ref()?
                        .has_logical_source_name_context()
                        .then_some(())?;
                    tcl_syntax::naming::authored_source_command_spelling(&row.slot)?
                };
                Some((label, &class.metadata))
            })
            .collect()
    }

    /// Capture current original class and instance source publications for readonly display.
    #[must_use]
    pub fn capture(analysis: &AnalysisResult) -> Option<Self> {
        let input = analysis.resolved_input.as_ref()?;
        let realm = analysis.retained_command_realm()?;
        let image = realm.original_source_image()?;
        analysis
            .matches_original_source_image(image, input.lexer_config())
            .then_some(())?;
        let cells = realm.original_class_display_publications(input)?;
        let mut rows = Vec::new();
        for (slot, cell) in &cells.cells {
            let (factory, instance) = match cell {
                ProjectClassCell::Class(class) => (Some(class.as_ref()), None),
                ProjectClassCell::Instance(instance) => (
                    Some(instance.class_declaration()),
                    Some(Arc::clone(instance)),
                ),
                ProjectClassCell::Blocker => (None, None),
            };
            let class = factory.and_then(|factory| {
                if !factory.factory().uncertain_operations().is_empty() {
                    return None;
                }
                if let Some(instance) = &instance {
                    if input.has_logical_source_name_context() {
                        instance.constructor().logical_constructor_shape(analysis)?;
                    } else {
                        instance.constructor().constructor_shape(analysis)?;
                    }
                }
                capture_class(factory, analysis)
            });
            rows.push(DisplayRow {
                slot: slot.clone(),
                class,
                instance,
            });
        }
        Some(Self {
            cells,
            realm: Arc::clone(analysis.retained_command_realm_arc()?),
            rows,
        })
    }
}

/// A selected original class and its independent current caller input.
/// Source-only constructor/member display cannot become Native dispatch.
pub struct OriginalProjectReceiverClass {
    class: ClassCard,
    input: ResolvedAnalysisInput,
    declaring_input: ResolvedAnalysisInput,
    policy: Option<NamePolicyProtocol>,
    owners: Vec<ClassCard>,
    hierarchy: crate::analyser::ClassHierarchy,
    method: NativeWord,
    collection: Option<crate::object_types::OriginalObjectCollectionSourceCandidates>,
    constructor_body: Option<crate::command_binding::OriginalSourceConstructorBodyAttempt>,
}
impl OriginalProjectReceiverClass {
    /// Actual selected original construction attempt and its independent own
    /// constructor-body coverage, when represented. It grants no inherited or
    /// default chain closure, operand observer effect, unchanged getter lookup,
    /// Native entry, allocated instance or normal completion.
    #[must_use]
    pub const fn constructor_body_source_coverage(
        &self,
    ) -> Option<&crate::command_binding::OriginalSourceConstructorBodyAttempt> {
        self.constructor_body.as_ref()
    }
    /// Actual collection source association, when this is an element hint.
    /// The retained source union explicitly preserves unknown contents.
    #[must_use]
    pub const fn collection_source(
        &self,
    ) -> Option<&crate::object_types::OriginalObjectCollectionSourceCandidates> {
        self.collection.as_ref()
    }
    /// The actual selected class metadata, independent of its report label.
    #[must_use]
    pub fn metadata(&self) -> &ClassDef {
        &self.class.metadata
    }
    /// The retained hierarchy used for source member-display selection.
    #[must_use]
    pub fn hierarchy(&self) -> &crate::analyser::ClassHierarchy {
        &self.hierarchy
    }
    /// The original declaring grammar retained by the selected factory.
    #[must_use]
    pub fn grammar(&self) -> Option<&'static tcl_registry::definer::DefinitionBodyGrammar> {
        self.class
            .factory
            .grammar(&self.declaring_input.context_registry())
    }
    /// Exact original member correspondence precedes presentation. The shared
    /// hierarchy resolves original relation rows; report maps cannot add owners.
    #[must_use]
    pub fn provides_method(&self) -> bool {
        let original = &self.method;
        let Some(name) =
            SourceAdviceNameInput::conditional_display_word(original, &self.input, self.policy)
        else {
            return false;
        };
        let Ok(text) = std::str::from_utf8(name.bytes()) else {
            return false;
        };
        let Some(grammar) = self.grammar() else {
            return false;
        };
        let owners = self
            .owners
            .iter()
            .map(|owner| owner.members.clone())
            .collect::<Vec<_>>();
        match crate::analyser::class_hierarchy::original_metadata::original_instance_method_display(
            &owners, 0, &name,
        ) {
            Some(Some(_member)) => return true,
            None => return false,
            Some(None) => {}
        }
        grammar.property_accessor_methods.contains(&text)
            || grammar
                .builtin_object_method(text, tcl_registry::definer::MethodReach::ObjectCommand)
                .is_some_and(|method| {
                    method.receiver == tcl_registry::definer::BuiltinMethodReceiver::AnyObject
                })
    }
}

fn capture_class(
    factory: &OriginalSourceClassDeclaration,
    analysis: &AnalysisResult,
) -> Option<ClassCard> {
    if !factory.factory().uncertain_operations().is_empty() {
        return None;
    }
    let members = crate::analyser::class_hierarchy::original_metadata::OriginalInstanceClassMetadata::capture(analysis, factory)?;
    Some(ClassCard {
        factory: factory.clone(),
        metadata: members.metadata().clone(),
        constructor_body: factory.constructor_body_source_coverage(analysis),
        members,
    })
}

fn finish(
    class: ClassCard,
    input: &ResolvedAnalysisInput,
    policy: Option<NamePolicyProtocol>,
    declaring_input: &ResolvedAnalysisInput,
    declaring_provider: &OriginalProjectClassCards,
    providers: &[OriginalProjectClassCards],
    method: &NativeWord,
) -> Option<OriginalProjectReceiverClass> {
    use std::collections::{HashMap, HashSet};
    let mut owners = vec![class.clone()];
    let project_complete = providers
        .iter()
        .filter(|provider| !std::ptr::eq(*provider, declaring_provider))
        .all(|provider| {
            provider.cells.complete
                && provider.matches_declaring_owner()
                && provider.rows.iter().all(|row| row.class.is_some())
        });
    // Provider occurrences remain independent even when complete source bytes,
    // sites, inputs and metadata compare equal. Only this exact selected
    // declaring inventory's immutable factory is already present as root.
    for provider in std::iter::once(declaring_provider).chain(
        providers
            .iter()
            .filter(|provider| !std::ptr::eq(*provider, declaring_provider)),
    ) {
        if !project_complete
            || !provider.cells.complete
            || !provider.matches_declaring_owner()
            || provider.rows.iter().any(|row| row.class.is_none())
            || provider.cells.policy != policy
        {
            continue;
        }
        for card in provider
            .rows
            .iter()
            .filter(|row| row.instance.is_none())
            .filter_map(|row| row.class.as_ref())
        {
            if std::ptr::eq(provider, declaring_provider)
                && std::ptr::eq(card.factory.factory(), class.factory.factory())
            {
                continue;
            }
            owners.push(card.clone());
        }
    }
    let mut classes = HashMap::new();
    let mut ambiguous = HashSet::new();
    for owner in &owners {
        let name = &owner.metadata.qualified_name;
        if classes
            .insert(name.clone(), owner.metadata.clone())
            .is_some()
        {
            ambiguous.insert(name.clone());
        }
    }
    classes.retain(|name, _| !ambiguous.contains(name));
    (classes.get(&class.metadata.qualified_name) == Some(&class.metadata)).then_some(())?;
    let hierarchy = crate::analyser::build_class_hierarchy(classes);
    Some(OriginalProjectReceiverClass {
        class,
        input: input.clone(),
        declaring_input: declaring_input.clone(),
        policy,
        owners,
        hierarchy,
        method: method.clone(),
        collection: None,
        constructor_body: None,
    })
}

/// Whole receiver command and genuine selected external source slot.
/// Stronger occupants, aliases, tombstones and unknown effects stay terminal.
/// Missing representation supplies neither absence nor class identity.
/// Providers are independent foreign-document inventories: the caller must
/// exclude its actual document owner before transport, never by source bytes.
#[must_use]
pub fn original_project_receiver_class(
    source: &str,
    analysis: &AnalysisResult,
    segment: &tcl_source::segment::SegmentedCommand,
    providers: &[OriginalProjectClassCards],
) -> Option<OriginalProjectReceiverClass> {
    original_project_receiver_class_in_unit(source, analysis, segment, providers, None)
}

/// Source display with an independently retained original CU for collection
/// insertion/extraction associations. Missing CU supplies no element hint.
#[must_use]
pub fn original_project_receiver_class_in_unit(
    source: &str,
    analysis: &AnalysisResult,
    segment: &tcl_source::segment::SegmentedCommand,
    providers: &[OriginalProjectClassCards],
    unit: Option<&crate::compilation_unit::CompilationUnit>,
) -> Option<OriginalProjectReceiverClass> {
    let sources = unit.and_then(|unit| {
        crate::object_types::OriginalObjectCollectionSources::capture(source, analysis, unit)
    });
    original_project_receiver_class_with_sources(
        source,
        analysis,
        segment,
        providers,
        sources.as_ref(),
    )
}

fn project_receiver_invocation_is_static(
    actual: &tcl_source::segment::SegmentedCommand,
    segment: &tcl_source::segment::SegmentedCommand,
    words: &[NativeWord],
) -> bool {
    if actual.span != segment.span
        || actual.argv != segment.argv
        || actual.texts != segment.texts
        || actual.word_fragments != segment.word_fragments
        || actual.single_token_word != segment.single_token_word
        || actual.expand_word != segment.expand_word
        || actual.is_partial != segment.is_partial
        || actual.partial_delimiter != segment.partial_delimiter
        || segment
            .expand_word
            .as_ref()
            .is_some_and(|expanded| expanded.iter().any(|expanded| *expanded))
    {
        return false;
    }
    // Operands can mutate tables before dispatch; this purpose has no effect
    // proof for dynamic operands and keeps them unavailable.
    if words
        .iter()
        .skip(1)
        .any(|word| tcl_syntax::word_rules::original_static_word_unicode_value(word).is_none())
    {
        return false;
    }
    true
}

/// The same source display over a once-captured actual CU collection inventory.
#[must_use]
pub fn original_project_receiver_class_with_sources(
    source: &str,
    analysis: &AnalysisResult,
    segment: &tcl_source::segment::SegmentedCommand,
    providers: &[OriginalProjectClassCards],
    sources: Option<&crate::object_types::OriginalObjectCollectionSources>,
) -> Option<OriginalProjectReceiverClass> {
    let offset = segment.argv.first()?.span.start();
    let (input, realm, words) = super::registered_original_words_at(source, analysis, offset)?;
    let binding = realm.invocation_at_source("", offset);
    let (actual, _) = binding.original_recorded_command()?;
    if !project_receiver_invocation_is_static(&actual, segment, &words) {
        return None;
    }
    if let Some(receipt) = realm.original_source_class_instance_words(input, &words) {
        if receipt.obligations().contains(
            &crate::command_binding::SourceCommandTransitionObligation::UnknownEarlierMutation,
        ) {
            return None;
        }
        let class = capture_class(receipt.instance().class_declaration(), analysis)?;
        if input.has_logical_source_name_context() {
            receipt
                .instance()
                .constructor()
                .logical_constructor_shape(analysis)?;
        } else {
            receipt
                .instance()
                .constructor()
                .constructor_shape(analysis)?;
        }
        let policy = receipt
            .instance()
            .class_declaration()
            .name_input()
            .native_input()
            .map(crate::signature_scan::name_value::SignatureSourceNameInput::policy);
        let local = OriginalProjectClassCards::capture(analysis)?;
        return finish(
            class,
            input,
            policy,
            input,
            &local,
            providers,
            words.get(1)?,
        );
    }
    if let Some(sources) = sources
        && let Some(collection) = sources.for_receiver(source, analysis, words.first()?, offset)
    {
        let mut selected: Option<OriginalProjectReceiverClass> = None;
        for element in collection.elements() {
            let candidate = constructor_receiver_class(
                source,
                analysis,
                &element.construction().words,
                providers,
                words.get(1)?,
            )?;
            if selected.as_ref().is_some_and(|previous| {
                previous.class.factory.factory() != candidate.class.factory.factory()
                    || previous.class.metadata != candidate.class.metadata
            }) {
                return None;
            }
            selected = Some(candidate);
        }
        let mut selected = selected?;
        selected.collection = Some(collection);
        return Some(selected);
    }
    let child = super::original_single_source_command_substitution(words.first()?);
    let (lookup_words, construction) = if let Some(child) = &child {
        (child.command().words.as_slice(), true)
    } else {
        tcl_syntax::word_rules::original_static_word_unicode_value(words.first()?)?;
        (words.as_slice(), false)
    };
    let lookup_offset = lookup_words.first()?.span().start();
    if construction {
        return constructor_receiver_class(
            source,
            analysis,
            lookup_words,
            providers,
            words.get(1)?,
        );
    }
    let selected = selected_row(source, analysis, lookup_offset, lookup_words, providers)?;
    selected.1.instance.as_ref()?;
    finish(
        selected.1.class.as_ref()?.clone(),
        input,
        selected.0.cells.policy,
        selected.0.cells.input.as_ref()?,
        selected.0,
        providers,
        words.get(1)?,
    )
}

fn constructor_receiver_class(
    source: &str,
    analysis: &AnalysisResult,
    lookup_words: &[NativeWord],
    providers: &[OriginalProjectClassCards],
    method: &NativeWord,
) -> Option<OriginalProjectReceiverClass> {
    let input = analysis.resolved_input.as_ref()?;
    if lookup_words
        .iter()
        .any(|word| tcl_syntax::word_rules::original_static_word_unicode_value(word).is_none())
    {
        return None;
    }
    let lookup_offset = lookup_words.first()?.span().start();
    if let Some(call) = super::source_constructor_call_at(source, analysis, lookup_offset) {
        (call.original_words() == lookup_words
            && !call.obligations().contains(
                &crate::command_binding::SourceCommandTransitionObligation::UnknownEarlierMutation,
            ))
        .then_some(())?;
        let shape = if input.has_logical_source_name_context() {
            call.logical_constructor_shape(analysis)?
        } else {
            call.constructor_shape(analysis)?
        };
        // The shape counts the effective argv, which an alias prefix lengthens.
        (call.arguments().len() >= shape.constructor_args_from()).then_some(())?;
        let class = capture_class(call.class_declaration(), analysis)?;
        let final_cards = OriginalProjectClassCards::capture(analysis)?;
        final_cards
            .rows
            .iter()
            .any(|row| {
                row.instance.is_none()
                    && row.class.as_ref().is_some_and(|current| {
                        std::ptr::eq(current.factory.factory(), class.factory.factory())
                    })
            })
            .then_some(())?;
        let policy = call
            .class_declaration()
            .name_input()
            .native_input()
            .map(crate::signature_scan::name_value::SignatureSourceNameInput::policy);
        let constructor_body = class
            .constructor_body
            .as_ref()
            .and_then(|coverage| coverage.for_source_attempt(analysis, lookup_words));
        let mut selected = finish(class, input, policy, input, &final_cards, providers, method)?;
        selected.constructor_body = constructor_body;
        return Some(selected);
    }
    let selected = selected_row(source, analysis, lookup_offset, lookup_words, providers)?;
    selected.1.instance.is_none().then_some(())?;
    let class = selected.1.class.as_ref()?;
    let selector = SourceAdviceNameInput::conditional_display_word(
        lookup_words.get(1)?,
        input,
        selected.0.cells.policy,
    )?;
    let shape = class.factory.display_constructor_shape(
        &class.metadata,
        &selector,
        &selected.0.cells.input.as_ref()?.context_registry(),
        None,
    )?;
    (lookup_words.len().checked_sub(1)? >= shape.constructor_args_from()).then_some(())?;
    let constructor_body = class
        .constructor_body
        .as_ref()
        .and_then(|coverage| coverage.for_source_attempt(analysis, lookup_words));
    let mut receiver = finish(
        class.clone(),
        input,
        selected.0.cells.policy,
        selected.0.cells.input.as_ref()?,
        selected.0,
        providers,
        method,
    )?;
    receiver.constructor_body = constructor_body;
    Some(receiver)
}

fn selected_row<'a>(
    source: &str,
    analysis: &AnalysisResult,
    offset: u32,
    words: &[NativeWord],
    providers: &'a [OriginalProjectClassCards],
) -> Option<(&'a OriginalProjectClassCards, &'a DisplayRow)> {
    let (input, realm, retained) = super::registered_original_words_at(source, analysis, offset)?;
    (retained == words).then_some(())?;
    if providers
        .iter()
        .any(|provider| !provider.cells.complete || !provider.matches_declaring_owner())
    {
        return None;
    }
    let rows = providers
        .iter()
        .filter(|provider| {
            provider.cells.input.as_ref().is_some_and(|declaring| {
                declaring.has_logical_source_name_context()
                    == input.has_logical_source_name_context()
            })
        })
        .flat_map(|provider| provider.rows.iter().map(move |row| (provider, row)))
        .collect::<Vec<_>>();
    let selected = if input.has_logical_source_name_context() {
        let candidates = super::source_logical_command_candidates_at(source, analysis, offset)?;
        if candidates.has_earlier_unknown_mutations()
            || candidates.has_lookup_operand_effects()
            || candidates.original_words() != words
        {
            return None;
        }
        let mut selected = None;
        for slot in candidates.external_header_coordinates()? {
            let matching = rows
                .iter()
                .copied()
                .filter(|(_, row)| &row.slot == slot)
                .collect::<Vec<_>>();
            if !matching.is_empty() {
                selected = Some(matching);
                break;
            }
        }
        selected?
    } else {
        let binding = realm.invocation_at_source("", offset);
        let (_, mut tokens) = binding.original_recorded_command()?;
        realm.stamp_original_tokens(&mut tokens);
        let lookup = tokens
            .source_binding
            .as_ref()?
            .original_static_head_lookup_for_tokens(&tokens)?;
        let publications = rows
            .iter()
            .map(|(provider, row)| Some((&row.slot, provider.cells.policy?, (*provider, *row))))
            .collect::<Option<Vec<_>>>()?;
        lookup.matching_external_source_advice_slots(analysis.resolved_registry()?, publications)?
    };
    let [selected] = selected.as_slice() else {
        return None;
    };
    Some(*selected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyser::Analyser;

    fn receiver(
        source: &str,
        dialect: &str,
        providers: &[OriginalProjectClassCards],
    ) -> Option<OriginalProjectReceiverClass> {
        let analysis = Analyser::new().analyse(source, dialect);
        let command = tcl_source::segment::segment_commands_with_offset_and_config(
            source,
            0,
            analysis.body_lexer_config?,
        )
        .pop()?;
        original_project_receiver_class(source, &analysis, &command, providers)
    }
    fn cards(source: &str, dialect: &str) -> OriginalProjectClassCards {
        OriginalProjectClassCards::capture(&Analyser::new().analyse(source, dialect))
            .expect(dialect)
    }

    fn collection_receiver(
        source: &str,
        dialect: &str,
        providers: &[OriginalProjectClassCards],
    ) -> Option<OriginalProjectReceiverClass> {
        let analysis = Analyser::new().analyse(source, dialect);
        let input = analysis.resolved_input.as_ref()?;
        let unit = crate::compilation_unit::CompilationUnit::build_with_analysis_input(
            source,
            crate::compilation_unit::UnitBuildOptions {
                registry: analysis.resolved_registry()?,
                defer_top_level: false,
                config: input.lexer_config(),
                dialect: Some(input.unit_profile()),
                external_call_sites: None,
                declared_commands: None,
            },
            None,
            input,
        );
        let command = tcl_source::segment::segment_commands_with_offset_and_config(
            source,
            0,
            input.lexer_config(),
        )
        .pop()?;
        original_project_receiver_class_in_unit(source, &analysis, &command, providers, Some(&unit))
    }

    #[test]
    fn project_class_collection_handles_and_loop_fields_retain_their_source_owner() {
        for dialect in ["tcl", "tcl8.6", "tcl9.0"] {
            let source = "oo::class create C {method ping {} {}}; dict set values key [C new]; set item [dict get $values key]; $item ping";
            let selected = collection_receiver(source, dialect, &[]).expect(dialect);
            assert!(selected.provides_method());
            assert!(matches!(
                selected.collection_source().unwrap().receiver_path(),
                crate::object_types::OriginalCollectionReceiverPath::HandleAssignment(_)
            ));
            for (storage, loop_source) in [
                (
                    "lappend values [C new]",
                    "foreach item $values {$item ping}",
                ),
                (
                    "dict set values key [C new]",
                    "dict for {key item} $values {$item ping}",
                ),
            ] {
                let source = format!(
                    "oo::class create C {{method ping {{}} {{}}}}; {storage}; {loop_source}"
                );
                let analysis = Analyser::new().analyse(&source, dialect);
                let input = analysis.resolved_input.as_ref().unwrap();
                let unit = crate::compilation_unit::CompilationUnit::build_with_analysis_input(
                    &source,
                    crate::compilation_unit::UnitBuildOptions {
                        registry: analysis.resolved_registry().unwrap(),
                        defer_top_level: false,
                        config: input.lexer_config(),
                        dialect: Some(input.unit_profile()),
                        external_call_sites: None,
                        declared_commands: None,
                    },
                    None,
                    input,
                );
                let offset = u32::try_from(source.rfind("$item ping").unwrap()).unwrap();
                let binding = analysis
                    .retained_command_realm()
                    .unwrap()
                    .invocation_at_source("", offset);
                let (command, _) = binding
                    .original_recorded_command()
                    .expect("actual retained loop body");
                let selected = original_project_receiver_class_in_unit(
                    &source,
                    &analysis,
                    &command,
                    &[],
                    Some(&unit),
                )
                .expect(&source);
                assert!(selected.provides_method(), "{dialect}: {source}");
                let collection = selected.collection_source().unwrap();
                assert!(collection.has_unknown_residual());
                assert!(matches!(
                    collection.receiver_path(),
                    crate::object_types::OriginalCollectionReceiverPath::LoopBinding { .. }
                ));
                assert_eq!(collection.elements().len(), 1);
            }
        }
    }
}
