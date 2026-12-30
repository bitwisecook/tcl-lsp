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

//! Original receiver declarations retained at an actual source read or dispatch.
//! These views grant navigation only, independently of method execution,
//! visibility, result, purity and nominal completion candidates.

mod by_name;

use tcl_binding::command_binding::ExecutedScriptWords;
use tcl_binding::command_binding::ir::CommandTokens;
use tcl_binding::command_binding::{
    SourceCommandTarget, SourceDefinitionMethodReference, SourceMethodReceiver,
    SourceReceiverMethodEntry,
};
use tcl_binding::declarations::{ClassDef, MethodDef};
use tcl_binding::signature_scan::scope::SignatureSourceNameInput;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_lexer::{SourceMap, Span};
use tcl_names::origin::SourceOriginKind;
use tcl_source::segment::SegmentedCommand;

pub use by_name::{
    ConstructedReceiver, MadeInstances, ObjectMethodRename, ObjectMethodSites,
    ReplacedManufacturers, WorkspaceCommands, WorkspaceMethodWord, WorkspaceMethodWords,
    class_object_calls, constructed_receiver, constructor_call_at, made_instances,
    object_method_rename_at, object_method_sites_at, selector_at, workspace_dispatch_at_command,
    workspace_method_words,
};
pub use by_name::{
    NamedDispatch, calls_unexported_method, dispatch_at_command, named_instance_class,
};

/// Original class and member selected by a retained temporal receiver receipt.
pub struct RetainedReceiverMethod<'a> {
    class: &'a ClassDef,
    receiver_class: &'a ClassDef,
    method: &'a MethodDef,
    metadata: &'a tcl_binding::declarations::OriginalSourceMethodMetadata,
    own_entry: Option<(SourceReceiverMethodEntry, u64)>,
    receiver: SourceMethodReceiver,
    selector: Span,
    editable_selector: bool,
    selector_input: tcl_binding::signature_scan::scope::SignatureSourceNameInput,
}

impl<'a> RetainedReceiverMethod<'a> {
    /// The class containing the selected declaration.
    #[must_use]
    pub fn class(&self) -> &'a ClassDef {
        self.class
    }

    /// The class of the receiver at this dispatch.
    #[must_use]
    pub fn receiver_class(&self) -> &'a ClassDef {
        self.receiver_class
    }

    /// The selected method declaration.
    #[must_use]
    pub fn method(&self) -> &'a MethodDef {
        self.method
    }

    /// The canonical source metadata for the selected declaration.
    #[must_use]
    pub fn metadata(&self) -> &'a tcl_binding::declarations::OriginalSourceMethodMetadata {
        self.metadata
    }

    /// The selected own-table entry and generation for an object method.
    #[must_use]
    pub fn own_entry(&self) -> Option<(&SourceReceiverMethodEntry, u64)> {
        self.own_entry
            .as_ref()
            .map(|(entry, generation)| (entry, *generation))
    }

    /// The kind of receiver used for this dispatch.
    #[must_use]
    pub fn receiver(&self) -> SourceMethodReceiver {
        self.receiver
    }

    /// The location of the written selector at this dispatch.
    #[must_use]
    pub fn selector(&self) -> Span {
        self.selector
    }

    /// Immutable original queried selector, independent of the canonical body
    /// name and the separate editable geometry receipt.
    #[must_use]
    pub fn original_selector_input(&self) -> &SignatureSourceNameInput {
        &self.selector_input
    }

    /// The static written selector eligible for a source edit.
    #[must_use]
    pub fn editable_selector(&self) -> Option<Span> {
        self.editable_selector.then_some(self.selector)
    }
}

/// Match the original class allocation, including overwritten declarations.
/// Neither the current slot nor a nominal class name can substitute for it.
#[must_use]
pub fn original_class<'a>(
    analysis: &'a AnalysisResult,
    source: &str,
    target: &SourceCommandTarget,
) -> Option<&'a ClassDef> {
    let allocation = target.implementation_allocation.as_ref()?;
    if !matches!(allocation.site.source.kind(), SourceOriginKind::Authored(bytes) if bytes.as_ref() == source.as_bytes())
    {
        return None;
    }
    let mut declarations = analysis
        .original_class_declarations()
        .filter(|declaration| declaration.declaration_site() == &allocation.site);
    let declaration = declarations.next()?;
    declarations
        .next()
        .is_none()
        .then_some(declaration.metadata())
}

/// Whether every lookup of this dispatch reaches the same class command, so
/// its words are the class's own method operands rather than a script.
#[must_use]
pub fn class_command_at(
    analysis: &AnalysisResult,
    source: &str,
    command: &SegmentedCommand,
) -> bool {
    let (Some(realm), Some(config)) = (
        analysis.retained_command_realm(),
        analysis.body_lexer_config,
    ) else {
        return false;
    };
    let tokens = CommandTokens::from_segmented(&SourceMap::new(source), config, command);
    let Some(head) = tokens.word_exprs.first() else {
        return false;
    };
    let binding = realm.invocation_at_source(command.name(), head.source().span.start());
    !binding.unknown
        && !binding.may_be_absent
        && matches!(binding.targets.as_slice(), [target]
            if target.kind == tcl_names::command::BindingKind::Class)
}

/// Original instance class at the authentic post-argument command head,
/// independently of whether its written selector names an existing method.
#[must_use]
pub fn class_at_command_head<'a>(
    analysis: &'a AnalysisResult,
    source: &str,
    command: &SegmentedCommand,
) -> Option<&'a ClassDef> {
    let realm = analysis.retained_command_realm()?;
    let config = analysis.body_lexer_config?;
    let tokens = CommandTokens::from_segmented(&SourceMap::new(source), config, command);
    let head = tokens.word_exprs.first()?;
    let offset = head.source().span.start();
    let binding = realm.invocation_at_source(command.name(), offset);
    if !matches!(binding.source_origin()?.kind(), SourceOriginKind::Authored(bytes)
        if bytes.as_ref() == source.as_bytes())
    {
        return None;
    }
    if head.sole_variable_substitution().is_some() {
        let accesses = realm.variable_accesses_for_invocation_args(offset);
        let mut classes = accesses
            .iter()
            .filter(|access| {
                head.sole_variable_substitution()
                    .is_some_and(|(_, site)| site == &access.source)
            })
            .filter(|access| binding.retains_object_instance_at_dispatch(access))
            .filter_map(|access| access.proved_object_instance())
            .filter_map(|proof| original_class(analysis, source, proof.class_target()));
        let first = classes.next()?;
        return classes
            .all(|class| class.name_span == first.name_span)
            .then_some(first);
    }
    let proof = binding
        .frozen_object_instance_at_dispatch(head)
        .or_else(|| binding.named_object_instance_at_dispatch())?;
    original_class(analysis, source, proof.class_target())
}

fn original_method<'a>(
    analysis: &'a AnalysisResult,
    source: &str,
    receiver_target: &SourceCommandTarget,
    entry: &SourceReceiverMethodEntry,
    selection: (
        Span,
        &tcl_binding::signature_scan::scope::SignatureSourceNameInput,
        bool,
    ),
    generation: Option<u64>,
) -> Option<RetainedReceiverMethod<'a>> {
    let (selector, selector_input, editable_selector) = selection;
    let (SignatureSourceNameInput::OriginalWord(_) | SignatureSourceNameInput::OriginalValue(_)) =
        selector_input
    else {
        return None;
    };

    if let Some(allocation) = entry.declaring_object() {
        let receiver_class = original_class(analysis, source, receiver_target)?;
        let metadata = original_own_method_metadata(analysis, source, allocation, entry)?;
        let method = metadata.metadata();
        return Some(RetainedReceiverMethod {
            class: receiver_class,
            receiver_class,
            method,
            metadata,
            own_entry: Some((entry.clone(), generation?)),
            receiver: entry.receiver(),
            selector,
            selector_input: selector_input.clone(),
            editable_selector,
        });
    }
    original_method_in_class(
        analysis,
        source,
        (receiver_target, entry.declaring_class()?),
        entry,
        selector,
        selector_input,
        editable_selector,
    )
}

/// Reborrow the canonical declaration of one independently retained own-table
/// entry. Current receiver/table currency and visibility remain caller duties.
pub(crate) fn original_own_method_metadata<'a>(
    analysis: &'a AnalysisResult,
    source: &str,
    allocation: &tcl_names::variable::SourceObjectAllocation,
    entry: &SourceReceiverMethodEntry,
) -> Option<&'a tcl_binding::declarations::OriginalSourceMethodMetadata> {
    if entry.declaring_object() != Some(allocation)
        || !matches!(entry.declaration().source.kind(), SourceOriginKind::Authored(bytes)
            if bytes.as_ref() == source.as_bytes())
        || !matches!(
            entry.frame(),
            tcl_names::variable::VariableExecutionFrame::ReceiverMethod { .. }
        )
    {
        return None;
    }
    let mut declarations = analysis
        .original_object_configurations()
        .filter(|configuration| configuration.target().instance().allocation() == allocation)
        .flat_map(|configuration| configuration.members().declarations())
        .filter(|declaration| {
            declaration.side() == tcl_model::class_members::MemberSide::ClassObject
                && declaration.declaration().site() == entry.declaration()
                && declaration.metadata().name_span == entry.name_source().span
        });
    let first = declarations.next()?;
    declarations.next().is_none().then_some(first)
}

fn original_method_in_class<'a>(
    analysis: &'a AnalysisResult,
    source: &str,
    targets: (&SourceCommandTarget, &SourceCommandTarget),
    entry: &SourceReceiverMethodEntry,
    selector: Span,
    selector_input: &tcl_binding::signature_scan::scope::SignatureSourceNameInput,
    editable_selector: bool,
) -> Option<RetainedReceiverMethod<'a>> {
    let (SignatureSourceNameInput::OriginalWord(_) | SignatureSourceNameInput::OriginalValue(_)) =
        selector_input
    else {
        return None;
    };
    if !matches!(entry.declaration().source.kind(), SourceOriginKind::Authored(bytes) if bytes.as_ref() == source.as_bytes())
        || !matches!(
            entry.frame(),
            tcl_names::variable::VariableExecutionFrame::ReceiverMethod { .. }
        )
    {
        return None;
    }
    let class = original_class(analysis, source, targets.1)?;
    let receiver_class = original_class(analysis, source, targets.0)?;
    let side = match entry.receiver() {
        SourceMethodReceiver::Instance => tcl_model::class_members::MemberSide::Instance,
        SourceMethodReceiver::Class => tcl_model::class_members::MemberSide::ClassObject,
    };
    let mut declarations = class.original_members.declarations().filter(|declaration| {
        declaration.side() == side
            && declaration.declaration().site() == entry.declaration()
            && declaration.metadata().name_span == entry.name_source().span
    });
    let metadata = declarations.next()?;
    let method = metadata.metadata();
    declarations
        .next()
        .is_none()
        .then_some(RetainedReceiverMethod {
            class,
            receiver_class,
            method,
            metadata,
            own_entry: None,
            receiver: entry.receiver(),
            selector,
            selector_input: selector_input.clone(),
            editable_selector,
        })
}

/// Resolve the original method declaration at this actual command, after argv.
/// A by-name view also reads the receiver as written.
#[must_use]
pub fn method_at_command<'a>(
    analysis: &'a AnalysisResult,
    source: &str,
    command: &SegmentedCommand,
) -> Option<RetainedReceiverMethod<'a>> {
    proved_method_at_command(analysis, source, command).or_else(|| {
        analysis
            .is_name_advice()
            .then(|| by_name::dispatched_method(analysis, source, command))
            .flatten()
    })
}

fn proved_method_at_command<'a>(
    analysis: &'a AnalysisResult,
    source: &str,
    command: &SegmentedCommand,
) -> Option<RetainedReceiverMethod<'a>> {
    let realm = analysis.retained_command_realm()?;
    let config = analysis.body_lexer_config?;
    let tokens = CommandTokens::from_segmented(&SourceMap::new(source), config, command);
    let head = tokens.word_exprs.first()?;
    let selector = command.argv.get(1)?.span;
    let offset = head.source().span.start();
    let binding = realm.invocation_at_source(command.name(), offset);
    if !matches!(binding.source_origin()?.kind(), SourceOriginKind::Authored(bytes) if bytes.as_ref() == source.as_bytes())
    {
        return None;
    }
    let method = binding.original_written_name_input(&tokens, 1)?;
    let editable_selector = tokens.word_exprs.get(1).is_some_and(|word| {
        use tcl_source::words::WordExpr;
        use tcl_source::words::WordPart;
        let static_word = match word {
            WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. } => true,
            WordExpr::Template { parts, .. } => parts
                .iter()
                .all(|part| matches!(part, WordPart::Text { .. })),
            _ => false,
        };
        static_word
            && method.original_word_key().is_some()
            && source.as_bytes().get(selector.as_range()) == Some(method.bytes())
    });
    if let Some((class, entry, generation)) =
        binding.receiver_self_method_entry(analysis.resolved_registry()?)
    {
        return original_method(
            analysis,
            source,
            class,
            entry,
            (selector, &method, editable_selector),
            Some(generation),
        );
    }
    if head.sole_variable_substitution().is_some() {
        return realm
            .variable_accesses_for_invocation_args(offset)
            .iter()
            .filter_map(|access| binding.object_receiver_method_entry(access, head))
            .filter(|(_, entry, _)| entry.is_exported())
            .find_map(|(class, entry, generation)| {
                original_method(
                    analysis,
                    source,
                    class,
                    entry,
                    (selector, &method, editable_selector),
                    Some(generation),
                )
            });
    }
    if let Some((class, entry, generation)) = binding.frozen_object_receiver_method_entry(head) {
        if !entry.is_exported() {
            return None;
        }
        return original_method(
            analysis,
            source,
            class,
            entry,
            (selector, &method, editable_selector),
            Some(generation),
        );
    }
    if let Some((class, entry, generation)) = binding.named_object_receiver_method_entry() {
        if !entry.is_exported() {
            return None;
        }
        return original_method(
            analysis,
            source,
            class,
            entry,
            (selector, &method, editable_selector),
            Some(generation),
        );
    }
    let (class, entry) = binding.class_definition_method_entry()?;
    if !class.prepended.is_empty() {
        return None;
    }
    if !entry.is_exported() {
        return None;
    }
    original_method(
        analysis,
        source,
        class,
        entry,
        (selector, &method, editable_selector),
        None,
    )
}

/// A method a command dispatches to whose declaration lives in another
/// document's source, reached through a sibling class the document
/// auto-loaded. Only its declaration site, name extent and side are retained:
/// the declaring document's own analysis owns the metadata.
/// A method dispatch whose declaration belongs to a different source.
#[derive(Debug, Clone)]
pub struct ForeignReceiverMethod {
    declaration: tcl_names::command::CommandAllocationSite,
    name_span: Span,
    side: tcl_model::class_members::MemberSide,
    selector: Span,
    selector_input: SignatureSourceNameInput,
}

impl ForeignReceiverMethod {
    /// The allocation site of the selected declaration.
    #[must_use]
    pub fn declaration(&self) -> &tcl_names::command::CommandAllocationSite {
        &self.declaration
    }

    /// The declaration's method-name span in its own source.
    #[must_use]
    pub fn name_span(&self) -> Span {
        self.name_span
    }

    /// The member side selected by the dispatch.
    #[must_use]
    pub fn side(&self) -> tcl_model::class_members::MemberSide {
        self.side
    }

    /// The written selector span in the consumer source.
    #[must_use]
    pub fn selector(&self) -> Span {
        self.selector
    }

    /// The retained original selector input.
    #[must_use]
    pub fn selector_input(&self) -> &SignatureSourceNameInput {
        &self.selector_input
    }

    /// Consume the receipt and take its owned declaration site and selector input.
    #[must_use]
    pub fn into_declaration_and_selector_input(
        self,
    ) -> (
        tcl_names::command::CommandAllocationSite,
        SignatureSourceNameInput,
    ) {
        (self.declaration, self.selector_input)
    }
}

/// [`method_at_command`]'s selection for a method declared in another
/// document's authored source. The dispatch proof is the same retained
/// receiver entry; only the declaration's owner differs.
#[must_use]
pub fn foreign_method_at_command(
    analysis: &AnalysisResult,
    source: &str,
    command: &SegmentedCommand,
) -> Option<ForeignReceiverMethod> {
    let realm = analysis.retained_command_realm()?;
    let config = analysis.body_lexer_config?;
    let tokens = CommandTokens::from_segmented(&SourceMap::new(source), config, command);
    let head = tokens.word_exprs.first()?;
    let selector = command.argv.get(1)?.span;
    let offset = head.source().span.start();
    let binding = realm.invocation_at_source(command.name(), offset);
    if !matches!(binding.source_origin()?.kind(), SourceOriginKind::Authored(bytes) if bytes.as_ref() == source.as_bytes())
    {
        return None;
    }
    let method = binding.original_written_name_input(&tokens, 1)?;
    let (SignatureSourceNameInput::OriginalWord(_) | SignatureSourceNameInput::OriginalValue(_)) =
        &method
    else {
        return None;
    };
    let entry = if let Some((_, entry, _)) =
        binding.receiver_self_method_entry(analysis.resolved_registry()?)
    {
        entry.clone()
    } else if head.sole_variable_substitution().is_some() {
        realm
            .variable_accesses_for_invocation_args(offset)
            .iter()
            .filter_map(|access| binding.object_receiver_method_entry(access, head))
            .map(|(_, entry, _)| entry.clone())
            .find(SourceReceiverMethodEntry::is_exported)?
    } else if let Some((_, entry, _)) = binding.frozen_object_receiver_method_entry(head) {
        entry.clone()
    } else if let Some((_, entry, _)) = binding.named_object_receiver_method_entry() {
        entry.clone()
    } else {
        let (class, entry) = binding.class_definition_method_entry()?;
        if !class.prepended.is_empty() {
            return None;
        }
        entry.clone()
    };
    if !entry.is_exported()
        || entry.declaring_object().is_some()
        || !matches!(entry.declaration().source.kind(), SourceOriginKind::Authored(bytes)
            if bytes.as_ref() != source.as_bytes())
        || !matches!(
            entry.frame(),
            tcl_names::variable::VariableExecutionFrame::ReceiverMethod { .. }
        )
    {
        return None;
    }
    Some(ForeignReceiverMethod {
        declaration: entry.declaration().clone(),
        name_span: entry.name_source().span,
        side: match entry.receiver() {
            SourceMethodReceiver::Instance => tcl_model::class_members::MemberSide::Instance,
            SourceMethodReceiver::Class => tcl_model::class_members::MemberSide::ClassObject,
        },
        selector,
        selector_input: method,
    })
}

/// Captured prefix names in independently selected deferred operands. The
/// original capture supplies declaration identity; registration supplies only
/// its role, never proof that a future callback executes this method. A
/// by-name view also reads the receiver as written.
#[must_use]
pub fn captured_methods_at_command<'a>(
    analysis: &'a AnalysisResult,
    source: &str,
    command: &SegmentedCommand,
) -> Vec<RetainedReceiverMethod<'a>> {
    let mut methods = proved_captured_methods_at_command(analysis, source, command);
    if analysis.is_name_advice() {
        for named in by_name::captured_methods(analysis, source, command) {
            if methods
                .iter()
                .all(|method| method.selector != named.selector)
            {
                methods.push(named);
            }
        }
    }
    methods
}

fn proved_captured_methods_at_command<'a>(
    analysis: &'a AnalysisResult,
    source: &str,
    command: &SegmentedCommand,
) -> Vec<RetainedReceiverMethod<'a>> {
    let Some(current) =
        tcl_ide_model::original_context::CurrentSourceContext::capture(source, analysis)
    else {
        return Vec::new();
    };
    let Some(realm) = analysis.retained_command_realm() else {
        return Vec::new();
    };
    let config = current.config();
    let mut tokens = CommandTokens::from_segmented(&SourceMap::new(source), config, command);
    let Some(head) = tokens.word_exprs.first() else {
        return Vec::new();
    };
    let binding = realm.invocation_at_source(command.name(), head.source().span.start());
    if !matches!(binding.source_origin().map(|origin| origin.kind()),
        Some(SourceOriginKind::Authored(bytes)) if bytes.as_ref() == source.as_bytes())
    {
        return Vec::new();
    }
    tokens.facts.source_binding = Some(binding.clone());
    let Some(input) = analysis.resolved_input.as_ref() else {
        return Vec::new();
    };
    let Some(metadata) =
        tcl_binding::registry_invocation::InvocationMetadataContext::for_analysis_input(
            current.registry(),
            input,
        )
    else {
        return Vec::new();
    };
    let Some(normal) =
        tcl_binding::registry_invocation::normal_representation_invocation_with_metadata_context(
            current.registry(),
            Some(metadata),
            &tokens,
        )
    else {
        return Vec::new();
    };
    let Some(deferred) = normal.deferred_script_source_argument_indices() else {
        return Vec::new();
    };
    binding
        .captured_method_prefix_arguments()
        .filter_map(|(argument, prefix)| {
            if !deferred.contains(&argument)
                || !matches!(prefix.capture_site().source.kind(),
                SourceOriginKind::Authored(bytes) if bytes.as_ref() == source.as_bytes())
            {
                return None;
            }
            let entry = prefix.method_entry();
            let input = prefix.original_selector_input();
            let editable = input
                .original_word_key()
                .and_then(|key| key.display())
                .and_then(|name| {
                    let base = tcl_names::origin::ExecutedScriptSource::literal_word_base(
                        source,
                        prefix.selector(),
                        name,
                        config,
                    )?;
                    Some(Span::new(
                        base,
                        base.checked_add(u32::try_from(name.len()).ok()?)?,
                    ))
                });
            original_method(
                analysis,
                source,
                prefix.receiver().class_target(),
                entry,
                (
                    editable.unwrap_or(prefix.selector().source().span),
                    input,
                    editable.is_some(),
                ),
                Some(prefix.receiver().dispatch_generation()),
            )
        })
        .collect()
}

/// Locate a written method selector with the shared executable-region walker.
/// The walker supplies source shape; the temporal receipt supplies identity.
#[must_use]
pub fn method_at_cursor<'a>(
    analysis: &'a AnalysisResult,
    source: &str,
    offset: u32,
) -> Option<RetainedReceiverMethod<'a>> {
    tcl_ide_model::original_context::CurrentSourceContext::capture(source, analysis)?;
    if let Some(reference) = definition_reference_at_cursor(analysis, source, offset) {
        return original_definition_reference(analysis, source, reference);
    }
    let mut selected = None;
    tcl_ide_model::executable_regions::visit_analysis_executable_commands(
        source,
        analysis,
        &mut |command, _, _| {
            if let Some(captured) = captured_methods_at_command(analysis, source, command)
                .into_iter()
                .find(|selected| selected.selector.as_range().contains(&(offset as usize)))
            {
                selected = Some(captured);
                return true;
            }
            if command
                .argv
                .get(1)
                .is_some_and(|word| word.span.start() <= offset && offset < word.span.end())
            {
                selected = method_at_command(analysis, source, command);
                return selected.is_some();
            }
            false
        },
    );
    selected
}

/// The original phase consumed this written metadata name. A known operand
/// with no method entry must not fall back to the document's later class map.
#[must_use]
pub fn definition_reference_at_cursor<'a>(
    analysis: &'a AnalysisResult,
    source: &str,
    offset: u32,
) -> Option<&'a SourceDefinitionMethodReference> {
    let mut references = analysis
        .retained_command_realm()?
        .definition_method_reference_inventories()
        .filter_map(|(_, references)| references)
        .flatten()
        .filter(|reference| {
            matches!(reference.invocation().source.kind(), SourceOriginKind::Authored(bytes) if bytes.as_ref() == source.as_bytes())
                && reference.name_span().as_range().contains(&(offset as usize))
        });
    let first = references.next()?;
    references.next().is_none().then_some(first)
}

fn original_definition_reference<'a>(
    analysis: &'a AnalysisResult,
    source: &str,
    reference: &SourceDefinitionMethodReference,
) -> Option<RetainedReceiverMethod<'a>> {
    if !matches!(reference.invocation().source.kind(), SourceOriginKind::Authored(bytes) if bytes.as_ref() == source.as_bytes())
    {
        return None;
    }
    original_method_in_class(
        analysis,
        source,
        (reference.class(), reference.declaring_class()),
        reference.method_entry()?,
        reference.name_span(),
        reference.original_name_input(),
        reference.editable_name_span() == Some(reference.name_span()),
    )
}

/// Definition-phase uses belonging to one original method. Its own declaration
/// remains available to cursor navigation and is added by declaration consumers.
#[must_use]
pub fn definition_method_reference_spans(
    analysis: &AnalysisResult,
    source: &str,
    class: &ClassDef,
    method: &MethodDef,
    receiver: SourceMethodReceiver,
) -> Vec<Span> {
    let Some(realm) = analysis.retained_command_realm() else {
        return Vec::new();
    };
    realm
        .definition_method_reference_inventories()
        .filter_map(|(_, references)| references)
        .flatten()
        .filter(|reference| {
            reference
                .method_entry()
                .is_none_or(|entry| entry.declaration() != reference.invocation())
        })
        .filter_map(|reference| original_definition_reference(analysis, source, reference))
        .filter(|selected| {
            selected.class.name_span == class.name_span
                && selected.method.name_span == method.name_span
                && selected.receiver == receiver
        })
        .filter_map(|selected| selected.editable_selector())
        .collect()
}

/// Editable executed selectors belonging to one original declaration.
/// Receiver names and the document's final class map never select this set.
#[must_use]
pub fn method_call_spans(
    analysis: &AnalysisResult,
    source: &str,
    class: &ClassDef,
    method: &MethodDef,
    receiver: SourceMethodReceiver,
) -> Vec<Span> {
    selected_method_reference_spans(
        analysis,
        source,
        MethodReferencePurpose::Dispatch,
        |selected| {
            selected.class.name_span == class.name_span
                && selected.method.name_span == method.name_span
                && selected.receiver == receiver
        },
    )
}

/// Calls on one original receiver class, including inherited member entries.
/// A workspace class-name candidate cannot replace this local allocation.
#[must_use]
pub fn method_calls_on_receiver(
    analysis: &AnalysisResult,
    source: &str,
    class: &ClassDef,
    method: &str,
    receiver: SourceMethodReceiver,
) -> Vec<Span> {
    selected_method_reference_spans(
        analysis,
        source,
        MethodReferencePurpose::Dispatch,
        |selected| {
            selected.receiver_class.name_span == class.name_span
                && selected.original_selector_input().bytes() == method.as_bytes()
                && selected.receiver == receiver
        },
    )
}

#[derive(Clone, Copy)]
enum MethodReferencePurpose {
    Dispatch,
    CapturedPrefix,
}

/// Original names frozen for deferred registration, independently of calls.
#[must_use]
pub fn captured_method_reference_spans(
    analysis: &AnalysisResult,
    source: &str,
    class: &ClassDef,
    method: &MethodDef,
    receiver: SourceMethodReceiver,
) -> Vec<Span> {
    selected_method_reference_spans(
        analysis,
        source,
        MethodReferencePurpose::CapturedPrefix,
        |selected| {
            selected.class.name_span == class.name_span
                && selected.method.name_span == method.name_span
                && selected.receiver == receiver
        },
    )
}

fn selected_method_reference_spans(
    analysis: &AnalysisResult,
    source: &str,
    purpose: MethodReferencePurpose,
    accepts: impl Fn(&RetainedReceiverMethod<'_>) -> bool,
) -> Vec<Span> {
    let mut spans = Vec::new();
    tcl_ide_model::executable_regions::visit_analysis_executable_commands(
        source,
        analysis,
        &mut |command, _, _| {
            let selected = match purpose {
                MethodReferencePurpose::Dispatch => method_at_command(analysis, source, command)
                    .into_iter()
                    .collect::<Vec<_>>(),
                MethodReferencePurpose::CapturedPrefix => {
                    captured_methods_at_command(analysis, source, command)
                }
            };
            for selected in selected {
                if accepts(&selected)
                    && let Some(span) = selected.editable_selector()
                {
                    spans.push(span);
                }
            }
            false
        },
    );
    spans.sort_unstable_by_key(|span| (span.start(), span.end()));
    spans.dedup();
    spans
}

/// A selected method whose original selector lacks an editable literal.
/// This supplies a whole-rename hazard, never a replacement source span.
#[must_use]
pub fn uneditable_method_selector(
    analysis: &AnalysisResult,
    source: &str,
    accepts: impl Fn(&RetainedReceiverMethod<'_>) -> bool,
) -> (
    Option<Span>,
    tcl_ide_model::executable_regions::PotentialSourceVisit,
) {
    let mut found = None;
    let coverage = tcl_ide_model::executable_regions::visit_checked_analysis_executable_commands(
        source,
        analysis,
        &mut |command, _, _| {
            if let Some(selected) = method_at_command(analysis, source, command)
                && selected.editable_selector().is_none()
                && accepts(&selected)
            {
                found = Some(selected.selector);
                return true;
            }
            false
        },
    );
    (found, coverage)
}

/// Type navigation at the original object read, independently of later argv.
#[must_use]
pub fn class_at_read<'a>(
    analysis: &'a AnalysisResult,
    source: &str,
    offset: u32,
) -> Option<&'a ClassDef> {
    let realm = analysis.retained_command_realm()?;
    let mut selected = None;
    tcl_ide_model::executable_regions::visit_analysis_executable_commands(
        source,
        analysis,
        &mut |command, _, _| {
            let Some(head) = command.argv.first() else {
                return false;
            };
            for access in realm.variable_accesses_for_invocation_args(head.span.start()) {
                if access.source.span.start() <= offset && offset < access.source.span.end() {
                    selected = access
                        .proved_object_instance()
                        .and_then(|proof| original_class(analysis, source, proof.class_target()));
                    return true;
                }
            }
            false
        },
    );
    selected
}
