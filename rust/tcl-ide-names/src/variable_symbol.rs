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

//! Readonly original variable symbols shared by editor providers.
//!
//! Selection requires the complete current source image and grammar. Symbol
//! equality compares the independently selected variable-table geometry and
//! naming policy. These helpers issue no cell lifetime, current value, alias
//! execution, normal-completion or native-compilation capability.

use crate::instance_variables::InstanceVariable;
use crate::named_variables::named_occurrences;
use std::ops::ControlFlow;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::signature_scan::variable_symbol::{
    OriginalVariableAliasTemplate, SignatureSourceVariableOccurrence, SignatureSourceVariableSymbol,
};
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::original_context::CurrentSourcePosition;
use tcl_lexer::Span;

use crate::variable_queries::{substituting_var_at_position, var_def_at_declaration_offset};

/// Select an authentic current-source variable occurrence. A retained but
/// unavailable original operand is definitive and blocks display-name lookup.
/// `Continue` permits the separate authored metadata consumer.
pub fn select<'a>(
    source: &str,
    analysis: &'a AnalysisResult,
    line: u32,
    character: u32,
) -> ControlFlow<Option<&'a SignatureSourceVariableOccurrence>> {
    let Some(position) = tcl_ide_model::original_context::CurrentSourcePosition::capture_variable(
        source, analysis, line, character,
    ) else {
        return ControlFlow::Break(None);
    };
    let (line, character) = position.line_character();
    if (!analysis.original_variable_symbols.is_empty()
        || !analysis.original_variable_symbol_conflicts.is_empty())
        && analysis.body_lexer_config.is_none_or(|config| {
            !analysis
                .matches_original_source_image(&tcl_lexer::SourceImage::document(source), config)
        })
    {
        return ControlFlow::Break(None);
    }
    if let Some(occurrence) =
        crate::variable_queries::original_variable_occurrence_at(source, analysis, line, character)
    {
        return ControlFlow::Break(Some(occurrence));
    }
    let offset = position.offset();
    if analysis.body_lexer_config.is_some_and(|config| {
        analysis
            .original_variable_root_in_source(
                &tcl_lexer::SourceImage::document(source),
                config,
                offset,
            )
            .is_some()
    }) || crate::variable_queries::original_variable_cursor_retained(
        source, analysis, line, character,
    ) {
        return ControlFlow::Break(None);
    }
    ControlFlow::Continue(())
}

/// One readonly navigation result. A caller template remains distinct from
/// original table-name geometry: it proves neither an entered alias nor a
/// successful store. Refactoring continues to use the original-only selector.
pub enum NavigationVariable<'a> {
    Original(&'a SignatureSourceVariableOccurrence),
    /// A word the frame's own rules relate to a variable, where the analysis
    /// cannot follow the frame's bindings.
    Named(Box<SignatureSourceVariableOccurrence>),
    LogicalRootSourceReference(LogicalRootSourceReference<'a>),
    NativeRootSourceReference(NativeRootSourceReference<'a>),
    /// A variable of the objects of a class, with the words that declare it.
    Instance {
        variable: InstanceVariable,
        declarations: Vec<Span>,
    },
    Alias(Box<OriginalVariableAliasTemplate>),
    LogicalFormal {
        procedure: Box<
            tcl_binding::registry_invocation::logical_formals::OriginalLogicalProcedureBindings,
        >,
        ordinal: usize,
    },
    Caller {
        name: String,
        offset: u32,
        bindings: Vec<crate::caller_frame::CallerFrameBinding>,
    },
}

/// A genuine undeclared Logical root reference with current Registry source
/// documentation. It supplies neither a declaration nor navigable references.
pub struct LogicalRootSourceReference<'a> {
    occurrence: &'a SignatureSourceVariableOccurrence,
}

impl<'a> LogicalRootSourceReference<'a> {
    #[must_use]
    pub const fn occurrence(&self) -> &'a SignatureSourceVariableOccurrence {
        self.occurrence
    }
}

/// Current Native-source root documentation through the exact read's original
/// frame or absolute qualification. This grants no variable navigation identity.
pub struct NativeRootSourceReference<'a> {
    occurrence: &'a SignatureSourceVariableOccurrence,
}

impl<'a> NativeRootSourceReference<'a> {
    #[must_use]
    pub const fn occurrence(&self) -> &'a SignatureSourceVariableOccurrence {
        self.occurrence
    }
}

impl NavigationVariable<'_> {
    pub fn declaration_spans(&self, analysis: &AnalysisResult) -> Vec<Span> {
        match self {
            Self::Original(occurrence) => declaration_spans(analysis, occurrence.symbol()),
            Self::Named(occurrence) => declaration_spans(analysis, occurrence.symbol()),
            Self::LogicalRootSourceReference(_) | Self::NativeRootSourceReference(_) => Vec::new(),
            Self::Alias(template) => declaration_spans(analysis, template.target_symbol()),
            Self::Instance { declarations, .. } => declarations.clone(),
            Self::LogicalFormal { procedure, ordinal } => {
                vec![procedure.formals()[*ordinal].declaration_span()]
            }
            Self::Caller { bindings, .. } => crate::caller_frame::primary_binding(bindings)
                .map_or_default(|binding| vec![binding.arg_span]),
        }
    }

    pub fn reference_spans(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        include_declaration: bool,
    ) -> Vec<Span> {
        match self {
            Self::LogicalRootSourceReference(_) | Self::NativeRootSourceReference(_) => Vec::new(),
            Self::Original(occurrence) => alias_template_reference_spans(
                source,
                analysis,
                occurrence.symbol(),
                include_declaration,
            ),
            Self::Named(occurrence) => alias_template_reference_spans(
                source,
                analysis,
                occurrence.symbol(),
                include_declaration,
            ),
            Self::Alias(template) => alias_template_reference_spans(
                source,
                analysis,
                template.target_symbol(),
                include_declaration,
            ),
            Self::Instance {
                variable,
                declarations,
            } => variable
                .words(source, analysis)
                .into_iter()
                .filter(|span| include_declaration || !declarations.contains(span))
                .collect(),
            Self::LogicalFormal { procedure, ordinal } => {
                let formal = &procedure.formals()[*ordinal];
                let mut spans = formal.references().iter().map(tcl_binding::registry_invocation::logical_formals::OriginalLogicalFormalReference::name_span).collect::<Vec<_>>();
                if include_declaration {
                    spans.push(formal.declaration_span());
                }
                spans
            }
            Self::Caller {
                name,
                offset,
                bindings,
            } => crate::caller_frame::caller_frame_reference_spans_from_bindings(
                analysis, source, *offset, name, bindings,
            )
            .into_iter()
            .filter(|span| {
                include_declaration
                    || !bindings
                        .iter()
                        .any(|binding| !binding.read_only && binding.arg_span == *span)
            })
            .collect(),
        }
    }

    pub fn hover_text(&self, analysis: &AnalysisResult) -> Option<String> {
        match self {
            Self::Original(occurrence) => hover_text(analysis, occurrence),
            Self::Named(occurrence) => hover_text(analysis, occurrence),
            Self::LogicalRootSourceReference(_) | Self::NativeRootSourceReference(_) => None,
            Self::Instance { variable, .. } => Some(format!(
                "**Variable** `{}`\n\nInstance variable of {}",
                variable.name(),
                variable
                    .classes()
                    .map(|class| format!("`{class}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
            Self::Alias(template) => Some(format!(
                "**Variable** `{}`\n\nConditional variable alias → `{}`. The original declaration relates these names. Target element, successful alias and binding continuity are unproved.",
                tcl_syntax::native_string::resident_name_label(template.local_name().as_bytes()),
                tcl_syntax::native_string::resident_name_label(
                    template.target_name_input().bytes()
                ),
            )),
            Self::LogicalFormal { procedure, ordinal } => Some(format!(
                "`{}` — declared Logical procedure parameter",
                procedure.formals()[*ordinal].name()
            )),
            Self::Caller { name, bindings, .. } => crate::caller_frame::primary_binding(bindings)
                .map(|binding| crate::caller_frame::caller_frame_hover_text(name, binding)),
        }
    }
}

/// Readonly reference spans for the variable at the cursor through the
/// navigation selector: original occurrences, alias templates, formals and
/// caller-frame bindings, as find-references lists them. `Break(None)` is a
/// definitive empty answer; `Continue` leaves the position to other tiers.
pub fn navigation_reference_spans(
    source: &str,
    analysis: &AnalysisResult,
    (line, character): (u32, u32),
    resolution: crate::call_resolution::CallResolution<'_>,
    include_declaration: bool,
) -> ControlFlow<Option<Vec<Span>>> {
    select_navigation(source, analysis, line, character, resolution).map_break(|selected| {
        selected.map(|variable| variable.reference_spans(source, analysis, include_declaration))
    })
}

/// Select current original variable navigation, allowing an undeclared read
/// only when the independently sealed caller template joins the call and
/// read in their actual source frame. Unavailable original operands remain
/// definitive; no display-name or same-named command fallback is permitted.
/// Logical callers retain their separate authored navigation consumer.
pub fn select_navigation<'a>(
    source: &str,
    analysis: &'a AnalysisResult,
    line: u32,
    character: u32,
    resolution: crate::call_resolution::CallResolution<'_>,
) -> ControlFlow<Option<NavigationVariable<'a>>> {
    if let Some(variable) = instance_navigation(source, analysis, line, character) {
        return ControlFlow::Break(Some(variable));
    }
    let proved = select_proved_navigation(source, analysis, line, character, resolution);
    if matches!(proved, ControlFlow::Break(Some(_))) {
        return proved;
    }
    named_occurrence_at(source, analysis, line, character)
        .map(|occurrence| NavigationVariable::Named(Box::new(occurrence)))
        .or_else(|| named_caller_binding(source, analysis, line, character, resolution))
        .map_or(proved, |variable| ControlFlow::Break(Some(variable)))
}

/// The calls that create the `$name` under the cursor through a callee's
/// `upvar`, with the callee read by name.
fn named_caller_binding<'a>(
    source: &str,
    analysis: &AnalysisResult,
    line: u32,
    character: u32,
    resolution: crate::call_resolution::CallResolution<'_>,
) -> Option<NavigationVariable<'a>> {
    let offset = byte_position(source, analysis, line, character)?;
    let reference =
        tcl_ide_model::source_structure::original_variable_reference_at(source, analysis, offset)?;
    let name = reference.root().to_owned();
    let bindings = crate::caller_frame::caller_frame_bindings(
        &analysis.for_name_advice(),
        source,
        analysis.resolved_profile()?,
        resolution,
        offset,
        &name,
    );
    (!bindings.is_empty()).then_some(NavigationVariable::Caller {
        name,
        offset,
        bindings,
    })
}

/// The instance variable of a class that the cursor names. The analysis holds
/// each method's words as that body's own, so this comes before its answer.
#[must_use]
pub fn instance_navigation<'a>(
    source: &str,
    analysis: &AnalysisResult,
    line: u32,
    character: u32,
) -> Option<NavigationVariable<'a>> {
    let offset = byte_position(source, analysis, line, character)?;
    let variable = InstanceVariable::at(source, analysis, offset)?;
    let declarations = variable.declarations(source, analysis);
    Some(NavigationVariable::Instance {
        variable,
        declarations,
    })
}

fn byte_position(
    source: &str,
    analysis: &AnalysisResult,
    line: u32,
    character: u32,
) -> Option<u32> {
    tcl_ide_model::original_context::CurrentSourcePosition::capture_variable(
        source, analysis, line, character,
    )
    .map(|position| position.offset())
}

/// The by-name occurrence under the cursor whose variable this document
/// declares.
fn named_occurrence_at(
    source: &str,
    analysis: &AnalysisResult,
    line: u32,
    character: u32,
) -> Option<SignatureSourceVariableOccurrence> {
    let offset = byte_position(source, analysis, line, character)?;
    let named = named_occurrences(analysis);
    // Only a named word can declare a variable the proved lookup left out.
    if !named
        .iter()
        .any(SignatureSourceVariableOccurrence::is_declaration)
    {
        return None;
    }
    named
        .into_iter()
        .chain(analysis.original_variable_symbols.iter().cloned())
        .filter(|occurrence| {
            occurrence.span().start() <= offset && offset < occurrence.span().end()
        })
        // `$k` in `$a($k)` is nearer than `$a`.
        .min_by_key(|occurrence| occurrence.span().len())
        .filter(|occurrence| !declaration_spans(analysis, occurrence.symbol()).is_empty())
}

fn select_proved_navigation<'a>(
    source: &str,
    analysis: &'a AnalysisResult,
    line: u32,
    character: u32,
    resolution: crate::call_resolution::CallResolution<'_>,
) -> ControlFlow<Option<NavigationVariable<'a>>> {
    let Some(position) = tcl_ide_model::original_context::CurrentSourcePosition::capture_variable(
        source, analysis, line, character,
    ) else {
        return ControlFlow::Break(None);
    };
    let (line, character) = position.line_character();
    // naming.minifier.logical-formal-binding-alpha
    // docs/design/analysis/name-resolution-proofs/logical-formal-binding-alpha.md
    // The sealed factory positively selects the full Logical source owner;
    // inherited authored simulation in the compatibility flag is separate.
    if let Some(formal) = logical_formal_navigation(source, analysis, line, character) {
        return ControlFlow::Break(Some(formal));
    }
    let selected = select(source, analysis, line, character);
    let Some(config) = analysis.body_lexer_config else {
        return ControlFlow::Break(None);
    };
    if !analysis.matches_original_source_image(&tcl_lexer::SourceImage::document(source), config) {
        return ControlFlow::Break(None);
    }
    let offset = position.offset();
    if let Some(template) = alias_template_at_offset(source, analysis, config, offset) {
        return ControlFlow::Break(Some(NavigationVariable::Alias(Box::new(template))));
    }
    if let Some(decision) =
        logical_navigation_disposition(source, analysis, config, offset, &selected)
    {
        return decision;
    }
    if analysis.allows_lexical_declaration_advice() {
        return selected.map_break(|selected| selected.map(NavigationVariable::Original));
    }
    let Some(profile) = analysis.resolved_profile() else {
        return ControlFlow::Break(None);
    };
    match selected {
        ControlFlow::Break(Some(occurrence)) => {
            if !declaration_spans(analysis, occurrence.symbol()).is_empty() {
                return ControlFlow::Break(Some(NavigationVariable::Original(occurrence)));
            }
            if let Some(reference) =
                native_root_source_reference(source, analysis, occurrence, offset)
            {
                return ControlFlow::Break(Some(NavigationVariable::NativeRootSourceReference(
                    reference,
                )));
            }
            // The genuine original read supplies geometry. The template,
            // rather than this text projection, supplies the frame relation.
            let tcl_binding::signature_scan::scope::SignatureSourceNameInput::OriginalVariableRoot(
                root,
            ) = occurrence.original_name_input()
            else {
                return ControlFlow::Break(None);
            };
            let Some(name) = root
                .name_span()
                .and_then(|span| source.get(span.as_range()))
            else {
                return ControlFlow::Break(None);
            };
            let bindings = crate::caller_frame::caller_frame_bindings(
                analysis, source, profile, resolution, offset, name,
            );
            ControlFlow::Break((!bindings.is_empty()).then(|| NavigationVariable::Caller {
                name: name.to_owned(),
                offset,
                bindings,
            }))
        }
        ControlFlow::Break(None) => ControlFlow::Break(None),
        ControlFlow::Continue(()) => {
            let Some(word) = tcl_ide_model::source_structure::original_cursor_word_value(
                source, analysis, offset,
            ) else {
                return ControlFlow::Continue(());
            };
            if crate::caller_frame::binding_at_offset(
                analysis, source, profile, resolution, offset, &word,
            )
            .is_none()
            {
                return ControlFlow::Continue(());
            }
            let bindings = crate::caller_frame::caller_frame_bindings(
                analysis, source, profile, resolution, offset, &word,
            );
            ControlFlow::Break((!bindings.is_empty()).then(|| NavigationVariable::Caller {
                name: word,
                offset,
                bindings,
            }))
        }
    }
}

fn logical_navigation_disposition<'a>(
    source: &str,
    analysis: &AnalysisResult,
    config: tcl_lexer::LexerConfig,
    offset: u32,
    selected: &ControlFlow<Option<&'a SignatureSourceVariableOccurrence>>,
) -> Option<ControlFlow<Option<NavigationVariable<'a>>>> {
    if let Some(advice) = analysis.logical_variable_scope_advice(
        &tcl_lexer::SourceImage::document(source),
        config,
        offset,
    ) {
        // Original variable roots retain syntax independently of Native table symbols.
        if let Some(reference) = tcl_ide_model::source_structure::original_variable_reference_at(
            source, analysis, offset,
        ) {
            return Some(if advice.variable_definition(reference.root()).is_some() {
                ControlFlow::Continue(())
            } else {
                ControlFlow::Break(
                    logical_root_source_reference(
                        source, analysis, &advice, &reference, offset, selected,
                    )
                    .map(NavigationVariable::LogicalRootSourceReference),
                )
            });
        }
        if analysis
            .original_variable_root_in_source(
                &tcl_lexer::SourceImage::document(source),
                config,
                offset,
            )
            .is_some()
        {
            return Some(ControlFlow::Break(None));
        }
        return Some(ControlFlow::Continue(()));
    }
    None
}

fn logical_root_source_reference<'a>(
    source: &str,
    analysis: &AnalysisResult,
    advice: &tcl_diagnostics::analyser::scope::LogicalVariableScopeAdvice<'_>,
    reference: &tcl_ide_model::source_structure::SourceVariableReference<'_>,
    cursor: u32,
    selected: &ControlFlow<Option<&'a SignatureSourceVariableOccurrence>>,
) -> Option<LogicalRootSourceReference<'a>> {
    use tcl_binding::signature_scan::scope::SignatureSourceNameInput;
    use tcl_binding::signature_scan::variable_symbol::SignatureSourceVariableSlot;
    let ControlFlow::Break(Some(occurrence)) = selected else {
        return None;
    };
    if !occurrence.matches_logical_source_view(
        &tcl_lexer::SourceImage::document(source),
        analysis.resolved_input.as_ref()?,
    ) {
        return None;
    }
    if !reference
        .name_span()
        .as_range()
        .contains(&(cursor as usize))
        || advice.variable_definition(reference.root()).is_some()
        || !declaration_spans(analysis, occurrence.symbol()).is_empty()
    {
        return None;
    }
    let SignatureSourceNameInput::OriginalVariableRoot(root) = occurrence.original_name_input()
    else {
        return None;
    };
    if root.name_span()? != reference.name_span() || root.part_span() != reference.whole_span() {
        return None;
    }
    let coordinate = advice.namespace_variable_coordinate(reference.root())?;
    let (holder, name) = tcl_syntax::naming::key_holder_and_tail(&coordinate);
    if holder != "::" {
        return None;
    }
    match occurrence.symbol().slot() {
        SignatureSourceVariableSlot::C { namespace, simple }
            if namespace.is_root() && simple.as_bytes() == name.as_bytes() => {}
        SignatureSourceVariableSlot::Jim(key) if key.as_bytes() == name.as_bytes() => {}
        SignatureSourceVariableSlot::C { .. }
        | SignatureSourceVariableSlot::Jim(_)
        | SignatureSourceVariableSlot::Local { .. } => return None,
    }
    let current = tcl_ide_model::original_context::CurrentSourceContext::capture(source, analysis)?;
    current
        .registry()
        .special_var_in_dialect(name, Some(current.context().context().authoring_query()))?;
    Some(LogicalRootSourceReference { occurrence })
}

fn native_root_source_reference<'a>(
    source: &str,
    analysis: &AnalysisResult,
    occurrence: &'a SignatureSourceVariableOccurrence,
    cursor: u32,
) -> Option<NativeRootSourceReference<'a>> {
    use tcl_binding::signature_scan::scope::SignatureSourceNameInput;
    use tcl_binding::signature_scan::variable_symbol::SignatureSourceVariableSlot;
    let current = tcl_ide_model::original_context::CurrentSourceContext::capture(source, analysis)?;
    let input = analysis.resolved_input.as_ref()?;
    if input.has_logical_source_name_context() || input.has_hosted_source_name_context() {
        return None;
    }
    let SignatureSourceNameInput::OriginalVariableRoot(root) = occurrence.original_name_input()
    else {
        return None;
    };
    let reference =
        tcl_ide_model::source_structure::original_variable_reference_at(source, analysis, cursor)?;
    if root.name_span()? != reference.name_span()
        || root.part_span() != reference.whole_span()
        || !reference
            .name_span()
            .as_range()
            .contains(&(cursor as usize))
        || !declaration_spans(analysis, occurrence.symbol()).is_empty()
    {
        return None;
    }
    let SignatureSourceVariableSlot::C { namespace, simple } = occurrence.symbol().slot() else {
        return None;
    };
    if !namespace.is_root() {
        return None;
    }
    let structure = tcl_ide_model::source_structure::SourceStructure::capture(
        source,
        Some(analysis),
        current.config(),
    )?;
    let span = structure.command_at(cursor)?;
    let command = structure
        .commands()
        .iter()
        .find(|command| command.span == span)?;
    let image = tcl_lexer::SourceImage::document(source);
    let mut tokens = tcl_binding::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::from_image(&image),
        current.config(),
        command,
    );
    analysis
        .retained_command_realm()?
        .stamp_original_tokens(&mut tokens);
    let read = tokens.variable_access_for_site(&tcl_source::words::SourceSite {
        span: root.source_span(),
        provenance: tcl_source::words::Provenance::Source,
    })?;
    let original_input = root.policy().recipe().combined_variable_input(root.bytes());
    let absolute = original_input.root().qualification()
        == tcl_syntax::naming::NativeNameQualification::Absolute;
    if read.context_alternatives().is_empty()
        || (!absolute && !native_source_read_has_root_frame(read))
    {
        return None;
    }
    let name = std::str::from_utf8(simple.as_bytes()).ok()?;
    current
        .registry()
        .special_var_in_dialect(name, Some(current.context().context().authoring_query()))?;
    Some(NativeRootSourceReference { occurrence })
}

fn native_source_read_has_root_frame(
    read: &tcl_binding::command_binding::SourceVariableAccess,
) -> bool {
    !read.context_alternatives().is_empty()
        && read.context_alternatives().iter().all(|context| {
            matches!(
                context.frame_kind,
                tcl_binding::var_resolve::VariableFrameKind::Global
            ) && context.namespace_known
                && context
                    .namespace_identity
                    .as_ref()
                    .and_then(tcl_names::namespace::SourceNamespaceKey::source_artifact_path)
                    .is_some_and(|path| path.is_root())
        })
}

fn logical_formal_navigation(
    source: &str,
    analysis: &AnalysisResult,
    line: u32,
    character: u32,
) -> Option<NavigationVariable<'static>> {
    let offset = tcl_ide_model::positions::byte_offset_at(
        &tcl_lexer::LineIndex::new(source),
        source,
        line,
        character,
    );
    if let Some(procedures) =
        tcl_binding::registry_invocation::logical_formals::original_logical_procedure_bindings(
            source, analysis,
        )
    {
        for procedure in procedures {
            if let Some(ordinal) = procedure
                .formals()
                .iter()
                .position(|formal| procedure.formal_at(offset) == Some(formal))
            {
                return Some(NavigationVariable::LogicalFormal {
                    procedure: Box::new(procedure),
                    ordinal,
                });
            }
        }
    }
    None
}

/// Original alias declaration geometry for go-to-declaration. The template's
/// conditional source relation supplies neither a live target nor rename edits.
pub fn alias_declaration_at_position(
    source: &str,
    analysis: &AnalysisResult,
    line: u32,
    character: u32,
) -> Option<Span> {
    let config = analysis.body_lexer_config?;
    let offset = tcl_ide_model::positions::byte_offset_at(
        &tcl_lexer::LineIndex::new(source),
        source,
        line,
        character,
    );
    alias_template_at_offset(source, analysis, config, offset)
        .map(|template| template.declaration_span())
}

fn alias_template_at_offset(
    source: &str,
    analysis: &AnalysisResult,
    config: tcl_lexer::LexerConfig,
    offset: u32,
) -> Option<OriginalVariableAliasTemplate> {
    let templates = analysis.original_variable_alias_templates_in_source(
        &tcl_lexer::SourceImage::document(source),
        config,
    )?;
    let mut matching = templates
        .into_iter()
        .filter(|template| template.span().start() <= offset && offset < template.span().end())
        .collect::<Vec<_>>();
    matching.sort_by_key(|template| template.span().end() - template.span().start());
    let first = matching.first()?;
    let shortest = first.span().end() - first.span().start();
    matching
        .iter()
        .take_while(|template| template.span().end() - template.span().start() == shortest)
        .all(|template| {
            template.target_symbol() == first.target_symbol()
                && template.original_frame() == first.original_frame()
                && template.local_name() == first.local_name()
        })
        .then(|| first.clone())
}

/// Select only genuine current namespace symbols whose checked outward C
/// coordinate equals the supplied compatibility query. No reporting table or
/// caller string constructs a symbol, and conflicting source policies refuse.
pub fn namespace_symbol_for_compatibility_key<'a>(
    source: &str,
    analysis: &'a AnalysisResult,
    key: &str,
) -> Option<&'a SignatureSourceVariableSymbol> {
    let config = analysis.body_lexer_config?;
    let image = tcl_lexer::SourceImage::document(source);
    analysis
        .matches_original_source_image(&image, config)
        .then_some(())?;
    let mut symbols = analysis
        .original_variable_symbols
        .iter()
        .filter(|occurrence| {
            occurrence.original_local_alias().is_none()
                && occurrence.symbol().checked_c_namespace_key().as_deref() == Some(key)
                && crate::original_name_edit::original_input_matches_source(
                    source,
                    analysis,
                    occurrence.original_name_input(),
                    occurrence.span(),
                )
        });
    let first = symbols.next()?.symbol();
    symbols
        .all(|occurrence| occurrence.symbol() == first)
        .then_some(first)
}

/// Match a nominated declaration to the independently selected current cursor.
/// Scope-tree lookup can nominate a record but cannot choose its source symbol.
/// Local frame identity is part of a direct symbol; conditional aliases must
/// additionally preserve their exact original caller frame and local spelling.
pub fn declaration_at_cursor<'a>(
    source: &str,
    analysis: &'a AnalysisResult,
    variable: &tcl_model::scope::VarDef,
    offset: u32,
) -> Option<tcl_diagnostics::analyser::OriginalVariableSourceDeclaration<'a>> {
    let config = analysis.body_lexer_config?;
    let image = tcl_lexer::SourceImage::document(source);
    let declaration = analysis.original_variable_declaration_in_source(&image, config, variable)?;
    let occurrence = analysis.original_variable_symbol_in_source(&image, config, offset);
    if let Some(alias) = declaration.alias_template() {
        if occurrence.is_some_and(|occurrence| {
            occurrence.symbol() == declaration.symbol()
                && occurrence.original_alias_declaration_span() == Some(alias.declaration_span())
                && occurrence.original_local_alias()
                    == Some((alias.original_frame(), alias.local_name()))
        }) {
            return Some(declaration);
        }
        let selected = alias_template_at_offset(source, analysis, config, offset)?;
        return (selected.target_symbol() == alias.target_symbol()
            && selected.original_frame() == alias.original_frame()
            && selected.local_name() == alias.local_name()
            && selected.declaration_span() == alias.declaration_span())
        .then_some(declaration);
    }
    (occurrence?.symbol() == declaration.symbol()).then_some(declaration)
}

pub fn alias_template_reference_spans(
    source: &str,
    analysis: &AnalysisResult,
    symbol: &SignatureSourceVariableSymbol,
    include_declaration: bool,
) -> Vec<Span> {
    let mut spans = reference_spans(analysis, symbol, include_declaration);
    if let Some(config) = analysis.body_lexer_config
        && let Some(templates) = analysis.original_variable_alias_templates_in_source(
            &tcl_lexer::SourceImage::document(source),
            config,
        )
    {
        spans.extend(
            templates
                .into_iter()
                .filter(|template| {
                    template.target_symbol() == symbol
                        && (include_declaration || !template.is_declaration())
                })
                .map(|template| template.span()),
        );
    }
    spans.sort_by_key(|span| (span.start(), span.end()));
    spans.dedup();
    spans
}

/// Original naming occurrences of one selected symbol, without reconstructed
/// reporting keys. The caller independently checks its current consumer source.
pub fn occurrences<'a>(
    analysis: &'a AnalysisResult,
    symbol: &'a SignatureSourceVariableSymbol,
) -> impl Iterator<Item = &'a SignatureSourceVariableOccurrence> {
    analysis
        .original_variable_symbols
        .iter()
        .filter(move |occurrence| occurrence.symbol() == symbol)
}

/// Exact declaration-name extents for readonly source navigation.
#[must_use]
pub fn declaration_spans(
    analysis: &AnalysisResult,
    symbol: &SignatureSourceVariableSymbol,
) -> Vec<Span> {
    let proved = spans(analysis, symbol, true, false);
    // The first word that writes or links the name declares it, unless only a
    // procedure's body holds it and a proved declaration stands outside.
    let in_body = |span: &Span| analysis.offset_is_inside_any_definition_body(span.start());
    named_occurrences(analysis)
        .iter()
        .find(|occurrence| occurrence.is_declaration() && occurrence.symbol() == symbol)
        .map(SignatureSourceVariableOccurrence::span)
        .filter(|named| {
            proved
                .iter()
                .all(|span| named.start() < span.start() && (!in_body(named) || in_body(span)))
        })
        .map_or(proved, |named| vec![named])
}

/// Exact occurrence extents, with an explicit declaration inclusion policy.
/// Words related by name alone are listed too.
#[must_use]
pub fn reference_spans(
    analysis: &AnalysisResult,
    symbol: &SignatureSourceVariableSymbol,
    include_declaration: bool,
) -> Vec<Span> {
    let declarations = declaration_spans(analysis, symbol);
    let mut spans = spans(analysis, symbol, include_declaration, true);
    spans.extend(
        named_occurrences(analysis)
            .iter()
            .filter(|occurrence| {
                occurrence.symbol() == symbol
                    && (include_declaration || !declarations.contains(&occurrence.span()))
            })
            .map(SignatureSourceVariableOccurrence::span),
    );
    spans.sort_by_key(|span| (span.start(), span.end()));
    spans.dedup();
    spans
}

fn spans(
    analysis: &AnalysisResult,
    symbol: &SignatureSourceVariableSymbol,
    declarations: bool,
    references: bool,
) -> Vec<Span> {
    let mut spans: Vec<_> = occurrences(analysis, symbol)
        .filter(|occurrence| {
            if occurrence.is_declaration() {
                declarations
            } else {
                references
            }
        })
        .map(SignatureSourceVariableOccurrence::span)
        .collect();
    spans.sort_by_key(|span| (span.start(), span.end()));
    spans.dedup();
    spans
}

/// Render original source naming facts. This does not infer a value or type
/// from the optional reporting scope tree.
#[must_use]
pub fn hover_text(
    analysis: &AnalysisResult,
    occurrence: &SignatureSourceVariableOccurrence,
) -> Option<String> {
    let declarations = declaration_spans(analysis, occurrence.symbol()).len();
    if declarations == 0 {
        return None;
    }
    let references = reference_spans(analysis, occurrence.symbol(), false).len();
    let input = occurrence.original_name_input();
    let label = tcl_syntax::native_string::resident_name_label(input.bytes());
    Some(format!(
        "**Variable** `{label}`\n\n{declarations} declaration(s) and {references} reference(s) in this document"
    ))
}

/// Current original source occurrences related to the actual declaration.
/// Conditional aliases remain readonly source candidates, with no successful
/// link, physical cell or editable-reference-set claim. Missing provenance is
/// definitive; reporting names and shared declaration spans are not identities.
#[must_use]
pub fn linked_var_reference_spans(
    source: &str,
    analysis: &AnalysisResult,
    var_def: &tcl_model::scope::VarDef,
    cursor: u32,
) -> Option<Vec<tcl_lexer::Span>> {
    let declaration = declaration_at_cursor(source, analysis, var_def, cursor)?;
    Some(
        alias_template_reference_spans(source, analysis, declaration.symbol(), true)
            .into_iter()
            .filter(|span| *span != declaration.declaration_span())
            .collect(),
    )
}

/// Logical namespace-variable coordinate for the cross-document tier.
/// Relative qualified occurrences require the same checked source namespace
/// as the in-document lookup; unknown callers supply no namespace.
/// Bare declarations use their independently retained declaration table.
#[must_use]
pub fn qualified_variable_cell_at(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    line: u32,
    character: u32,
) -> Option<String> {
    if !analysis.allows_lexical_declaration_advice()
        || !std::ptr::eq(analysis.resolved_profile()?, dialect)
    {
        return None;
    }
    let cursor_off = CurrentSourcePosition::capture(source, analysis, line, character)?.offset();
    let scope = analysis.logical_variable_scope_advice(
        &tcl_lexer::SourceImage::document(source),
        analysis.body_lexer_config?,
        cursor_off,
    )?;
    if let Some(name) = substituting_var_at_position(source, analysis, line, character, cursor_off)
    {
        let base = name.as_str();
        if !tcl_syntax::naming::is_qualified(base.as_bytes()) {
            return None;
        }
        return scope.namespace_variable_coordinate(base);
    }
    var_def_at_declaration_offset(&analysis.global_scope, cursor_off)
        .and_then(|variable| declaration_at_cursor(source, analysis, variable, cursor_off))
        .and_then(|declaration| declaration.symbol().checked_c_namespace_key())
        .or_else(|| logical_variable_write_coordinate(source, analysis, cursor_off, &scope))
}

fn logical_variable_write_coordinate(
    source: &str,
    analysis: &AnalysisResult,
    cursor: u32,
    scope: &tcl_diagnostics::analyser::scope::LogicalVariableScopeAdvice<'_>,
) -> Option<String> {
    let context = analysis.resolved_input.as_ref()?.context_registry();
    let mut coordinate = None;
    for advice in &analysis.original_variable_write_advice {
        let span = advice.span();
        if !(span.start() <= cursor
            && cursor < span.end()
            && advice.matches_context(&context)
            && crate::original_name_edit::original_input_matches_source(
                source,
                analysis,
                advice.original_name_input(),
                span,
            ))
        {
            continue;
        }
        let input = advice.original_name_input();
        let protocol = input.policy().recipe();
        let selected = match advice.receiver_form().input_form(protocol, input.bytes())? {
            tcl_syntax::naming::NativeVariableInputForm::Combined(bytes) => {
                protocol.combined_variable_input(bytes)
            }
            tcl_syntax::naming::NativeVariableInputForm::Separate { root, element } => {
                protocol.separate_variable_input(root, element)
            }
        };
        let written = std::str::from_utf8(selected.root().selected()).ok()?;
        let current = scope.namespace_variable_coordinate(written)?;
        if coordinate
            .as_ref()
            .is_some_and(|previous| previous != &current)
        {
            return None;
        }
        coordinate = Some(current);
    }
    coordinate
}
