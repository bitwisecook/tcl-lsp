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

//! Conditional source selectors joined to original member declarations.

use crate::analyser::AnalysisResult;
use std::cell::{OnceCell, RefCell};
use std::rc::Rc;
use tcl_binding::command_binding::OriginalSourceCommandTransitionAdvice;
use tcl_binding::command_binding::class_metadata::original_instance_metadata_order_for_inventory;
use tcl_binding::declarations::ClassDef;
use tcl_binding::declarations::{OriginalSourceMethodMetadata, OriginalSourcePropertyMetadata};
use tcl_binding::registry_invocation::{
    OriginalSourceDefinitionMemberRegion, OriginalSourceDefinitionMemberScriptBody,
    OriginalSourceScriptBody,
};
use tcl_binding::signature_scan::original_name::SourceDeclarationMetadata;
use tcl_binding::signature_scan::scope::SignatureSourceNameInput;
use tcl_lexer::{SourceImage, Span};
use tcl_model::class_members::MemberSide;
use tcl_names::word::SignatureSourceNameKey;
use tcl_registry::definer::{
    CallableRole, DefinitionMemberNamePurpose, MemberEffect, MemberReceiver,
};

/// The class records of one query, with what every reference in it reads.
struct ClassRecords<'a> {
    records: Vec<&'a SourceDeclarationMetadata<ClassDef>>,
    occupied: Vec<&'a tcl_binding::signature_scan::scope::SignatureSourceCommand>,
    instance_methods: Vec<OnceCell<Option<Vec<OriginalSourceMethodMetadata>>>>,
    regions: RefCell<Vec<Rc<OriginalSourceDefinitionMemberRegion>>>,
}

impl<'a> ClassRecords<'a> {
    fn new(analysis: &'a AnalysisResult) -> Self {
        let records = analysis.original_class_declarations().collect::<Vec<_>>();
        Self {
            instance_methods: vec![OnceCell::new(); records.len()],
            records,
            occupied: analysis
                .original_procedure_declarations()
                .map(SourceDeclarationMetadata::name)
                .collect(),
            regions: RefCell::default(),
        }
    }

    fn instance_methods(&self, index: usize) -> Option<&[OriginalSourceMethodMetadata]> {
        self.instance_methods
            .get(index)?
            .get_or_init(|| {
                self.records[index]
                    .metadata()
                    .original_members
                    .methods(MemberSide::Instance)
            })
            .as_deref()
    }

    /// The whole member region of `body`, read once for all its members.
    fn region(
        &self,
        context: &tcl_registry::model::ContextRegistry,
        body: &OriginalSourceScriptBody,
    ) -> Option<Rc<OriginalSourceDefinitionMemberRegion>> {
        let known = self
            .regions
            .borrow()
            .iter()
            .find(|region| {
                region.source_region() == body.content_span() && region.parent_body() == body
            })
            .map(Rc::clone);
        if known.is_some() {
            return known;
        }
        let region = Rc::new(body.definition_member_region(context, body.content_span())?);
        self.regions.borrow_mut().push(Rc::clone(&region));
        Some(region)
    }
}

/// Independent applicability debts of a readonly source correspondence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginalSourceSelfMethodReferenceObligation {
    /// Source declarations have not been proved successfully installed.
    DeclarationApplicability,
    /// The original member body has not been proved entered.
    MemberBodyEntry,
    /// No current receiver allocation or method frame is supplied.
    ReceiverApplicability,
    /// The selected source helper does not prove actual method dispatch.
    MethodLookupApplicability,
    /// Source roles do not close command, execution or variable observers.
    ObserverApplicability,
    /// Declared source relations do not prove a runtime inheritance graph.
    InheritanceApplicability,
}

/// One possible direct self selector under its original member-body issuer.
/// This retains canonical source correspondence, never a receiver entry,
/// invocation frame, complete occurrence census or replacement authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalSourceSelfMethodReference {
    declaring_class: SourceDeclarationMetadata<ClassDef>,
    method: OriginalSourceMethodMetadata,
    body_class: SourceDeclarationMetadata<ClassDef>,
    body_method: OriginalSourceMethodMetadata,
    body: OriginalSourceDefinitionMemberScriptBody,
    body_correspondence:
        tcl_binding::registry_invocation::OriginalSourceDefinitionMemberBodyCorrespondence,
    selector: SignatureSourceNameInput,
    selector_span: Span,
    source_schema: OriginalSourceCommandTransitionAdvice,
    obligations: Vec<OriginalSourceSelfMethodReferenceObligation>,
}

/// One possible direct self selector joined to an original instance property.
/// It is source advice only; property installation and accessor dispatch remain
/// unproved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalSourceSelfPropertyReference {
    declaring_class: SourceDeclarationMetadata<ClassDef>,
    property: OriginalSourcePropertyMetadata,
    body_class: SourceDeclarationMetadata<ClassDef>,
    body_method: OriginalSourceMethodMetadata,
    body: OriginalSourceDefinitionMemberScriptBody,
    selector: SignatureSourceNameInput,
    selector_span: Span,
    command_span: Span,
    obligations: Vec<OriginalSourceSelfPropertyReferenceObligation>,
}

/// Separate conditions not proved by an original property source selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginalSourceSelfPropertyReferenceObligation {
    /// The property declaration may not be installed at the observed call.
    DeclarationApplicability,
    /// The enclosing method body may not be entered in a live object frame.
    MemberBodyEntry,
    /// The source does not establish a current receiver allocation.
    ReceiverApplicability,
    /// Property slot lookup and accessor execution remain unproved.
    PropertyLookupApplicability,
    /// Other source effects or observers may add references.
    ObserverApplicability,
    /// Declared relation advice does not prove runtime inheritance.
    InheritanceApplicability,
}

impl OriginalSourceSelfPropertyReference {
    /// Exact original class declaring this source property.
    #[must_use]
    pub const fn declaring_class(&self) -> &SourceDeclarationMetadata<ClassDef> {
        &self.declaring_class
    }
    /// Retained original property declaration and source-name owner.
    #[must_use]
    pub const fn property(&self) -> &OriginalSourcePropertyMetadata {
        &self.property
    }
    /// Exact original class whose member body contains this selector.
    #[must_use]
    pub const fn body_class(&self) -> &SourceDeclarationMetadata<ClassDef> {
        &self.body_class
    }
    /// Original enclosing callable member declaration.
    #[must_use]
    pub const fn body_method(&self) -> &OriginalSourceMethodMetadata {
        &self.body_method
    }
    /// Authentic selected callable body and its parent source lineage.
    #[must_use]
    pub const fn body(&self) -> &OriginalSourceDefinitionMemberScriptBody {
        &self.body
    }
    /// Original source selector name, distinct from property lookup.
    #[must_use]
    pub const fn selector_input(&self) -> &SignatureSourceNameInput {
        &self.selector
    }
    /// Original selector content extent for readonly presentation.
    #[must_use]
    pub const fn selector_span(&self) -> Span {
        self.selector_span
    }
    /// Original command extent retained by the source catalogue issuer.
    #[must_use]
    pub const fn command_span(&self) -> Span {
        self.command_span
    }
    /// Unresolved applicability conditions retained independently of geometry.
    #[must_use]
    pub fn obligations(&self) -> &[OriginalSourceSelfPropertyReferenceObligation] {
        &self.obligations
    }
}

/// Positive-only self selectors whose exact original source name selects one
/// declared instance property. This does not prove a complete occurrence
/// census, installed property state, or runtime dispatch.
#[must_use]
pub fn original_source_self_property_references(
    source: &str,
    analysis: &AnalysisResult,
) -> Option<Vec<OriginalSourceSelfPropertyReference>> {
    let input = analysis.resolved_input.as_ref()?;
    let config = input.lexer_config();
    let image = SourceImage::document(source);
    let realm = analysis.retained_command_realm()?;
    if analysis.body_lexer_config != Some(config)
        || !analysis.matches_original_source_image(&image, config)
        || !realm.matches_resolved_analysis_input(input)
    {
        return None;
    }
    let context = input.context_registry();
    let tape = realm.source_transition_advice_tape(&context);
    let tape = tape.as_ref().as_ref()?;
    let classes = ClassRecords::new(analysis);
    if classes.records.iter().any(|class| {
        !class
            .metadata()
            .original_properties
            .side_matches_producer_input(MemberSide::Instance, analysis)
    }) {
        return None;
    }
    let mut result = tape
        .original_definition_member_source_catalogue()
        .filter_map(|advice| capture_property(source, analysis, &classes, advice))
        .collect::<Vec<_>>();
    result.sort_by_key(|reference| {
        (
            reference.selector_span.start(),
            reference.selector_span.end(),
        )
    });
    result.dedup();
    Some(result)
}

fn capture_property(
    source: &str,
    analysis: &AnalysisResult,
    classes: &ClassRecords<'_>,
    advice: &OriginalSourceCommandTransitionAdvice,
) -> Option<OriginalSourceSelfPropertyReference> {
    let (body, selector_word) = checked_member_source_schema(source, analysis, advice)?;
    let context = analysis.resolved_input.as_ref()?.context_registry();
    let (records, occupied) = (&classes.records, &classes.occupied);
    let (body_index, body_method, correspondence) =
        original_body_owner(&context, &body, advice, classes)?;
    let body = tcl_binding::registry_invocation::OriginalSourceDefinitionMemberBodyCorrespondence::declaration_body(&correspondence).clone();
    let key = SignatureSourceNameKey::from_original_native_word(
        &selector_word,
        tcl_syntax::word_rules::WordValueRules::from_config(&selector_word.config()),
        body_method.original_name_input().policy(),
    )?;
    let selector = SignatureSourceNameInput::OriginalWord(key);
    let order = original_instance_metadata_order_for_inventory(records, body_index, occupied)?;
    for index in order {
        let class = *records.get(index)?;
        let mut properties = class
            .metadata()
            .original_properties
            .properties_for_analysis(MemberSide::Instance, analysis)?
            .into_iter()
            .filter(|property| {
                property.original_name_input().policy() == selector.policy()
                    && property.original_name_input().bytes() == selector.bytes()
            });
        let Some(property) = properties.next() else {
            continue;
        };
        if properties.next().is_some() {
            return None;
        }
        return Some(OriginalSourceSelfPropertyReference {
            declaring_class: (*class).clone(),
            property: property.clone(),
            body_class: (*records[body_index]).clone(),
            body_method: body_method.clone(),
            body,
            selector,
            selector_span: selector_word.content_span().ok()?,
            command_span: Span::new(
                advice.original_words().first()?.span().start(),
                advice.original_words().last()?.span().end(),
            ),
            obligations: vec![
                OriginalSourceSelfPropertyReferenceObligation::DeclarationApplicability,
                OriginalSourceSelfPropertyReferenceObligation::MemberBodyEntry,
                OriginalSourceSelfPropertyReferenceObligation::ReceiverApplicability,
                OriginalSourceSelfPropertyReferenceObligation::PropertyLookupApplicability,
                OriginalSourceSelfPropertyReferenceObligation::ObserverApplicability,
                OriginalSourceSelfPropertyReferenceObligation::InheritanceApplicability,
            ],
        });
    }
    None
}

impl OriginalSourceSelfMethodReference {
    /// Exact canonical source class publishing the selected declaration.
    #[must_use]
    pub const fn declaring_class(&self) -> &SourceDeclarationMetadata<ClassDef> {
        &self.declaring_class
    }
    /// Canonical member input, declaration site, formals and body.
    #[must_use]
    pub const fn method(&self) -> &OriginalSourceMethodMetadata {
        &self.method
    }
    /// Source class whose original callable body contains the selector.
    #[must_use]
    pub const fn body_class(&self) -> &SourceDeclarationMetadata<ClassDef> {
        &self.body_class
    }
    /// Exact original caller member, including its formals and definition parent.
    #[must_use]
    pub const fn body_method(&self) -> &OriginalSourceMethodMetadata {
        &self.body_method
    }
    /// Genuine member script issuer; it supplies no entered method frame.
    #[must_use]
    pub const fn body(&self) -> &OriginalSourceDefinitionMemberScriptBody {
        &self.body
    }
    /// Separate conditional catalogue issuer, with its applicability intact.
    #[must_use]
    pub fn catalogue_body(&self) -> &OriginalSourceDefinitionMemberScriptBody {
        tcl_binding::registry_invocation::OriginalSourceDefinitionMemberBodyCorrespondence::catalogue_body(
            &self.body_correspondence,
        )
    }
    /// Original selector naming input; reported strings cannot replace it.
    #[must_use]
    pub const fn selector_input(&self) -> &SignatureSourceNameInput {
        &self.selector
    }
    /// Original readonly selector extent; this is not an edit recipe.
    #[must_use]
    pub const fn selector_span(&self) -> Span {
        self.selector_span
    }
    /// Original command extent retained by the selected transition advice.
    #[must_use]
    pub fn command_span(&self) -> Option<Span> {
        let words = self.source_schema.original_words();
        Some(Span::new(
            words.first()?.span().start(),
            words.last()?.span().end(),
        ))
    }
    /// The original command keeps its selected schema and unknown-source debts.
    #[must_use]
    pub const fn source_schema(&self) -> &OriginalSourceCommandTransitionAdvice {
        &self.source_schema
    }
    /// Successful declarations, entry, receiver, lookup and observers remain open.
    #[must_use]
    pub fn obligations(&self) -> &[OriginalSourceSelfMethodReferenceObligation] {
        &self.obligations
    }
}

/// Partial positive source occurrences from authentic member-body catalogues.
/// Missing whole-source/input ownership returns None. A present vector still
/// contains partial positives only; missing or conflicting correspondence yields
/// no row, and an empty vector supplies no census, absence or dispatch conclusion.
#[must_use]
pub fn original_source_self_method_references(
    source: &str,
    analysis: &AnalysisResult,
) -> Option<Vec<OriginalSourceSelfMethodReference>> {
    let input = analysis.resolved_input.as_ref()?;
    let config = input.lexer_config();
    let image = SourceImage::document(source);
    let realm = analysis.retained_command_realm()?;
    if analysis.body_lexer_config != Some(config)
        || !analysis.matches_original_source_image(&image, config)
        || !realm.matches_resolved_analysis_input(input)
    {
        return None;
    }
    let context = input.context_registry();
    let tape = realm.source_transition_advice_tape(&context);
    let tape = tape.as_ref().as_ref()?;
    let classes = ClassRecords::new(analysis);
    let mut result = tape
        .original_definition_member_source_catalogue()
        .filter_map(|advice| capture(source, analysis, &classes, advice))
        .flatten()
        .collect::<Vec<_>>();
    result.sort_by_key(|reference| {
        (
            reference.selector_span.start(),
            reference.selector_span.end(),
        )
    });
    result.dedup();
    Some(result)
}

fn capture(
    source: &str,
    analysis: &AnalysisResult,
    classes: &ClassRecords<'_>,
    advice: &OriginalSourceCommandTransitionAdvice,
) -> Option<Vec<OriginalSourceSelfMethodReference>> {
    let (body, selector_word) = checked_member_source_schema(source, analysis, advice)?;
    let context = analysis.resolved_input.as_ref()?.context_registry();
    let (records, occupied) = (&classes.records, &classes.occupied);
    let (body_index, body_method, body_correspondence) =
        original_body_owner(&context, &body, advice, classes)?;
    let body = tcl_binding::registry_invocation::OriginalSourceDefinitionMemberBodyCorrespondence::declaration_body(&body_correspondence).clone();
    let key = SignatureSourceNameKey::from_original_native_word(
        &selector_word,
        tcl_syntax::word_rules::WordValueRules::from_config(&selector_word.config()),
        body_method.original_name_input().policy(),
    )?;
    let selector = SignatureSourceNameInput::OriginalWord(key);
    let row = |index: usize, method: OriginalSourceMethodMetadata| {
        Some(OriginalSourceSelfMethodReference {
            declaring_class: (*records.get(index)?).clone(),
            method,
            body_class: (*records[body_index]).clone(),
            body_method: body_method.clone(),
            body: body.clone(),
            body_correspondence: body_correspondence.clone(),
            selector: selector.clone(),
            selector_span: selector_word.content_span().ok()?,
            source_schema: advice.clone(),
            obligations: vec![
                OriginalSourceSelfMethodReferenceObligation::DeclarationApplicability,
                OriginalSourceSelfMethodReferenceObligation::MemberBodyEntry,
                OriginalSourceSelfMethodReferenceObligation::ReceiverApplicability,
                OriginalSourceSelfMethodReferenceObligation::MethodLookupApplicability,
                OriginalSourceSelfMethodReferenceObligation::ObserverApplicability,
                OriginalSourceSelfMethodReferenceObligation::InheritanceApplicability,
            ],
        })
    };
    let own = original_instance_metadata_order_for_inventory(records, body_index, occupied)?;
    match first_source_method(classes, &own, &selector, body_index) {
        SourceMethodLookup::Found(index, method) => return Some(vec![row(index, *method)?]),
        SourceMethodLookup::Ambiguous => return None,
        SourceMethodLookup::Absent => {}
    }
    // Nothing on the body class's own resolution order declares the name, so
    // `my NAME` can only dispatch on an object of a class whose order reaches
    // the body class: each such class contributes its first declaration.
    let mut rows: Vec<OriginalSourceSelfMethodReference> = Vec::new();
    for receiver in (0..records.len()).filter(|&index| index != body_index) {
        let Some(order) =
            original_instance_metadata_order_for_inventory(records, receiver, occupied)
        else {
            continue;
        };
        if !order.contains(&body_index) {
            continue;
        }
        let (index, method) = match first_source_method(classes, &order, &selector, body_index) {
            SourceMethodLookup::Found(index, method) => (index, *method),
            SourceMethodLookup::Ambiguous => return None,
            SourceMethodLookup::Absent => continue,
        };
        let candidate = row(index, method)?;
        if !rows.iter().any(|existing| {
            existing.declaring_class == candidate.declaring_class
                && existing.method == candidate.method
        }) {
            rows.push(candidate);
        }
    }
    Some(rows)
}

/// The first declaration of a selector along one source resolution order.
enum SourceMethodLookup {
    Found(usize, Box<OriginalSourceMethodMetadata>),
    /// No class on the order declares it.
    Absent,
    /// The first declaring class declares it twice, or a record is missing.
    Ambiguous,
}

/// A private method is visible only to bodies its own class declares, so
/// lookup from `body_class` passes over another class's private method.
fn first_source_method(
    classes: &ClassRecords<'_>,
    order: &[usize],
    selector: &SignatureSourceNameInput,
    body_class: usize,
) -> SourceMethodLookup {
    for &index in order {
        let Some((class, methods)) = classes
            .records
            .get(index)
            .zip(classes.instance_methods(index))
        else {
            return SourceMethodLookup::Ambiguous;
        };
        let mut methods = methods.iter().filter(|method| {
            method.name_purpose() == DefinitionMemberNamePurpose::TclOoMethod
                && method.original_name_input().policy() == selector.policy()
                && method.original_name_input().bytes() == selector.bytes()
                && method
                    .name_purpose()
                    .admits(selector.policy().recipe(), selector.bytes())
                && (index == body_class
                    || class
                        .metadata()
                        .methods
                        .get(&method.metadata().name)
                        .is_none_or(|declared| {
                            declared.visibility
                                != tcl_registry::definer::DeclaredMemberVisibility::Private.as_str()
                        }))
        });
        let Some(method) = methods.next() else {
            continue;
        };
        if methods.next().is_some() {
            return SourceMethodLookup::Ambiguous;
        }
        return SourceMethodLookup::Found(index, Box::new(method.clone()));
    }
    SourceMethodLookup::Absent
}

fn checked_member_source_schema(
    source: &str,
    analysis: &AnalysisResult,
    advice: &OriginalSourceCommandTransitionAdvice,
) -> Option<(
    OriginalSourceDefinitionMemberScriptBody,
    tcl_lexer::NativeWord,
)> {
    use tcl_binding::registry_invocation::source_structure::source_transition_words_from_advice;
    let input = analysis.resolved_input.as_ref()?;
    let config = input.lexer_config();
    let image = SourceImage::document(source);
    let context = input.context_registry();
    let realm = analysis.retained_command_realm()?;
    let body = advice.original_definition_member_source_body()?;
    if !advice.matches_source(&image, config)
        || !advice.matches_context(&context)
        || !body.matches_source(&image, config)
        || !body.matches_context(&context)
        || !body
            .receiver_grammar(&context)?
            .profile
            .members_use_receiver_methods()
        || !matches!(
            body.member_row()?.effect,
            MemberEffect::Callable {
                role: CallableRole::Method,
                ..
            }
        )
        || body.member_row()?.receiver != MemberReceiver::Instance
    {
        return None;
    }
    let source_words =
        source_transition_words_from_advice(source, config, &context, advice.clone())?;
    // The canonical source schema cannot donate a contextual helper to a
    // different original spelling. Registry owns rooted/global availability;
    // the actual full context must select this exact descriptor for the head.
    let original_head = advice.original_words().first()?;
    if original_head.group().expand {
        return None;
    }
    let head = tcl_syntax::word_rules::original_static_word_unicode_value(original_head)?;
    let selected = context
        .context()
        .resolve_spec(context.commands().facts(), std::str::from_utf8(&head).ok()?)?;
    if source_words.with_source_schema(&context, |schema| {
        std::ptr::eq(selected, schema.authored_source_descriptors().command)
            && schema
                .semantics
                .traits
                .contains(tcl_registry::Traits::TCLOO_SELF_DISPATCH)
            && schema.facts().arity_accepts_frozen_arguments() == Some(true)
    }) != Some(true)
    {
        return None;
    }
    let checked =
        tcl_binding::realm::CommandBindingRealm::original_member_reference_source_catalogue_advice(
            realm,
            input,
            advice.original_words(),
        )?;
    if &checked != advice {
        return None;
    }
    let tcl_binding::registry_invocation::InvocationWordOrigin::Written(written) =
        source_words.origins().get(1)?
    else {
        return None;
    };
    let selector = advice.original_words().get(*written)?;
    if advice.arguments().first()?.original != *selector || selector.group().expand {
        return None;
    }
    Some((body.clone(), selector.clone()))
}

fn original_body_owner<'a>(
    context: &tcl_registry::model::ContextRegistry,
    body: &OriginalSourceDefinitionMemberScriptBody,
    advice: &OriginalSourceCommandTransitionAdvice,
    classes: &ClassRecords<'a>,
) -> Option<(
    usize,
    &'a OriginalSourceMethodMetadata,
    tcl_binding::registry_invocation::OriginalSourceDefinitionMemberBodyCorrespondence,
)> {
    let member_region = classes.region(context, body.original_parent_body())?;
    let original =
        member_region.original_command_words_at(body.original_words().first()?.span().start())?;
    if original != body.original_words() {
        return None;
    }
    let parameters =
        member_region.argument_words_for_role(original, tcl_registry::ArgRole::ParamList)?;
    let [parameters] = parameters.as_slice() else {
        return None;
    };
    let mut owners = classes
        .records
        .iter()
        .copied()
        .enumerate()
        .flat_map(|(index, class)| {
            class
                .metadata()
                .original_members
                .declarations()
                .filter_map(move |method| {
                    (method.side() == MemberSide::Instance
                        && method.name_purpose() == DefinitionMemberNamePurpose::TclOoMethod
                        && method.body_word() == Some(body.original_container())
                        && method.parameters_word() == Some(*parameters)
                        && method.declaration().site().offset == original.first()?.span().start()
                        && method.declaration().site().source == class.declaration_site().source
                        && method.declaration().site().source == advice.site().source
                        && !method.metadata().params_computed
                        && !method.native_class_delegate()
                        && method.forward_prefix().is_none())
                    .then_some(())?;
                    let correspondence = body.original_source_correspondence_in_parent(
                        context,
                        &*classes.region(context, method.definition_parent()?)?,
                    )?;
                    Some((index, method, correspondence))
                })
        });
    let first = owners.next()?;
    owners.next().is_none().then_some(first)
}
