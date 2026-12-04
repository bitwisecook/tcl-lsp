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

//! A conservative, registry-driven static model of a Tk widget tree.
//!
//! This module deliberately models only source facts that can be recovered
//! without running Tcl.  In particular, a variable or command substitution in
//! a widget path is an uncertainty, never a guessed widget.  Command identity,
//! constructor shape, geometry-manager membership and nested executable bodies
//! all come from the shared registry and executable-region walker.

use std::collections::{BTreeMap, BTreeSet};
use tcl_dialect::model::SurfaceQuery;
use tcl_registry::facts::FactView;

use serde::{Deserialize, Serialize};
use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_compiler::registry_invocation::segmented_command_arguments;
use tcl_lexer::{LexerConfig, NativeWord, Span};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::hooks::AnalyserHookId;
use tcl_registry::hover::OptionSpec;
use tcl_registry::spec::resolve_option_prefix;
use tcl_registry::tk_geometry::TkGeometryContainerPolicy;
use tcl_registry::{CommandSpec, InvocationWord, InvocationWords, Traits};
use tcl_source::segment::SegmentedCommand;

use crate::executable_regions::{ExecutableContext, visit_analysis_executable_commands};
use tcl_dialect::model::SpecSurface;

/// The current JSON-compatible Tk UI model schema version.
pub const TK_UI_SCHEMA_VERSION: u32 = 1;

/// Maximum number of individual abstentions retained in one UI-model
/// response. Large generated UIs can contain thousands of equivalent dynamic
/// paths; retaining a deterministic prefix keeps the response useful without
/// allowing uncertainty detail to dominate transport or editor rendering.
pub const MAX_TK_UI_UNCERTAINTIES: usize = 200;

/// Maximum number of statically constructed widgets retained in one model,
/// excluding the implicit root. This bounds the serialised response and the
/// editor's recursive DOM work for generated or otherwise untrusted source.
pub const MAX_TK_UI_WIDGETS: usize = 1_000;

/// Maximum lexical widget-path nesting retained by the recursive model and
/// editor renderers. Tk permits deeply nested windows, but an untrusted source
/// document must not be able to force unbounded recursion in an LSP/MCP host.
pub const MAX_TK_UI_PATH_DEPTH: usize = 256;

/// A source byte range, using a half-open `start..end` convention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TkSourceSpan {
    /// First byte in the source range.
    pub start: u32,
    /// One byte past the source range.
    pub end: u32,
}

impl From<Span> for TkSourceSpan {
    fn from(span: Span) -> Self {
        Self {
            start: span.start(),
            end: span.end(),
        }
    }
}

/// A statically known option value and where it was written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TkLiteralOption {
    /// The Tcl value after lexical unquoting.
    pub value: String,
    /// The source word that supplied `value`.
    pub source: TkSourceSpan,
}

/// The source locations that establish a widget fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TkWidgetSource {
    /// The complete constructor command.
    pub command: TkSourceSpan,
    /// The widget-path argument.
    pub path: TkSourceSpan,
}

/// A widget in the static Tk hierarchy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TkWidget {
    /// Canonical Tcl widget path, such as `.toolbar.save`.
    pub path: String,
    /// Validated source pathname parent; `None` for the root or an older
    /// deserialized model that predates this optional field.
    #[serde(default)]
    pub source_parent_path: Option<String>,
    /// Registry-resolved constructor identity, such as `ttk::button`.
    pub constructor: String,
    /// Literal constructor options, keyed in deterministic lexical order.
    pub options: BTreeMap<String, TkLiteralOption>,
    /// The direct geometry-manager invocation, when one is statically known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub geometry: Option<TkGeometryPlacement>,
    /// Children whose lexical widget path makes this widget their parent.
    pub children: Vec<TkWidget>,
    /// The source that created this widget.
    pub source: TkWidgetSource,
    /// Whether this constructor is direct or appears in a potentially executed
    /// body such as a procedure, branch, callback, or lambda.
    pub certainty: TkFactCertainty,
}

/// Source-model certainty; this supplies no actual runtime construction proof.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TkFactCertainty {
    /// A literal model fact in the document's direct source region.
    Certain,
    /// The command is in a body whose execution depends on runtime flow.
    Potential,
}

/// A direct registry-declared geometry-manager placement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TkGeometryPlacement {
    /// Registry-resolved geometry-manager identity.
    pub manager: String,
    /// Literal manager options, keyed in deterministic lexical order.
    pub options: BTreeMap<String, TkLiteralOption>,
    /// The complete geometry-manager command.
    pub source: TkSourceSpan,
    /// The source widget-path argument claimed by this manager.
    pub target: TkSourceSpan,
    /// Effective geometry container after applying the registry-declared
    /// container option, or `None` when that option was dynamic/invalid.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    /// Whether this placement is direct or appears in a potentially executed
    /// body.
    pub certainty: TkFactCertainty,
}

/// Why a source construct was deliberately not made into a static fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TkUncertaintyKind {
    /// The complete current source input is missing, unavailable or stale.
    SourceContextUnavailable,
    /// A constructor's declared path argument was dynamic or invalid.
    DynamicWidgetPath,
    /// A geometry manager's first argument was dynamic or not a widget path.
    DynamicGeometryTarget,
    /// A geometry manager's effective container was dynamic or invalid.
    DynamicGeometryContainer,
    /// A geometry manager used a form other than its direct target form.
    UnsupportedGeometryForm,
    /// A source command was syntactically partial and cannot be trusted.
    PartialCommand,
    /// A static widget named a parent not constructed in this source model.
    UnknownWidgetParent,
    /// A direct manager targeted a widget not constructed in this source model.
    UnknownGeometryTarget,
    /// A literal `-in` container was not constructed in this source model.
    UnknownGeometryContainer,
    /// Multiple constructors named the same static widget path.
    DuplicateWidgetPath,
    /// An option's value or shape could not be represented as a literal.
    NonLiteralOption,
    /// A fact occurs inside a body whose execution is not statically proven.
    PotentialExecution,
    /// A later widget instance operation changes state the static model does
    /// not fold into the constructor fact.
    PostConstructorMutation,
    /// A destroy/rename-like operation changes a previously created widget's
    /// lifetime or command identity.
    WidgetLifecycleMutation,
    /// More static widget constructors were found than the bounded model can
    /// safely retain and render.
    WidgetLimitReached,
}

/// An explicit abstention made while modelling the source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TkUiUncertainty {
    /// Classification of the unavailable fact.
    pub kind: TkUncertaintyKind,
    /// The command or word responsible for the abstention.
    pub source: TkSourceSpan,
    /// A concise, user-facing explanation.
    pub message: String,
}

/// A container claimed by more than one direct geometry manager.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TkGeometryConflict {
    /// The effective geometry container, including a literal registry-declared
    /// `-in` override when present.
    pub container: String,
    /// Distinct registry-resolved managers, in deterministic order.
    pub managers: Vec<String>,
    /// All manager calls participating in the conflict.
    pub placements: Vec<TkGeometryConflictPlacement>,
}

/// One source placement contributing to a geometry conflict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TkGeometryConflictPlacement {
    /// The widget claimed by this manager.
    pub widget: String,
    /// Registry-resolved geometry-manager identity.
    pub manager: String,
    /// The complete manager command's source range.
    pub source: TkSourceSpan,
}

/// Versioned static Tk UI data for one source document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TkUiModel {
    /// Version of this model's serialised schema.
    pub schema_version: u32,
    /// Whether Tcl's Tk package is statically active for this document.
    pub tk_active: bool,
    /// The implicit Tk root widget (`.`), present only when [`Self::tk_active`]
    /// is true.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root: Option<TkWidget>,
    /// Number of widgets including the implicit root when Tk is active, or zero
    /// when it is not active. This includes statically recognised widgets
    /// omitted by [`MAX_TK_UI_WIDGETS`].
    pub widget_count: usize,
    /// Static widgets omitted after [`MAX_TK_UI_WIDGETS`] were retained.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub widgets_truncated: usize,
    /// Widgets whose static parent was not constructed in this source.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub orphan_widgets: Vec<TkWidget>,
    /// Facts that are dynamic, malformed, or otherwise intentionally absent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uncertainties: Vec<TkUiUncertainty>,
    /// Additional uncertainty records omitted after
    /// [`MAX_TK_UI_UNCERTAINTIES`] were retained.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub uncertainties_truncated: usize,
    /// Mixed-manager claims grouped by lexical container.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub geometry_conflicts: Vec<TkGeometryConflict>,
    /// URI supplied by a host after analysis, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_uri: Option<String>,
    /// Document version supplied by a host after analysis, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_version: Option<i32>,
    /// SHA-256 of the document text supplied by a host after analysis, if any.
    ///
    /// Some LSP clients do not expose the version they assigned to an open
    /// document. Those clients use this opaque snapshot fingerprint to reject
    /// a response produced from a different server-side text snapshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_sha256: Option<String>,
}

#[derive(Debug, Clone)]
struct CollectedWidget {
    constructor: String,
    options: BTreeMap<String, TkLiteralOption>,
    source: TkWidgetSource,
    geometry: Option<TkGeometryPlacement>,
    certainty: TkFactCertainty,
}

#[derive(Debug, Clone)]
struct CollectedPlacement {
    widget: String,
    placement: TkGeometryPlacement,
    container_policy: TkGeometryContainerPolicy,
}

#[derive(Debug, Clone)]
struct PendingWidgetCall {
    method: String,
    arguments: Vec<PendingInvocationWord>,
    source: TkSourceSpan,
}

#[derive(Debug, Clone)]
enum PendingInvocationWord {
    Literal(String),
    KnownBytes(Vec<u8>),
    Dynamic,
    DynamicNonOption,
    Expanded,
    Opaque,
}

impl PendingInvocationWord {
    fn from_registry(word: InvocationWord<'_>) -> Self {
        match word {
            InvocationWord::Literal(value) => Self::Literal(value.to_owned()),
            InvocationWord::KnownBytes(value) => Self::KnownBytes(value.to_vec()),
            InvocationWord::Dynamic | InvocationWord::ArrayElementName { .. } => Self::Dynamic,
            InvocationWord::DynamicNonOption => Self::DynamicNonOption,
            InvocationWord::Expanded => Self::Expanded,
            InvocationWord::Opaque => Self::Opaque,
        }
    }

    fn as_registry(&self) -> InvocationWord<'_> {
        match self {
            Self::Literal(value) => InvocationWord::Literal(value),
            Self::KnownBytes(value) => InvocationWord::KnownBytes(value),
            Self::Dynamic => InvocationWord::Dynamic,
            Self::DynamicNonOption => InvocationWord::DynamicNonOption,
            Self::Expanded => InvocationWord::Expanded,
            Self::Opaque => InvocationWord::Opaque,
        }
    }
}

#[derive(Default)]
struct TkAnalysis {
    widgets: BTreeMap<String, CollectedWidget>,
    widgets_truncated: usize,
    active_placements: BTreeMap<String, CollectedPlacement>,
    geometry_conflicts: Vec<TkGeometryConflict>,
    pending_widget_calls: BTreeMap<String, Vec<PendingWidgetCall>>,
    pending_lifecycle: BTreeMap<String, Vec<TkSourceSpan>>,
    uncertainties: Vec<TkUiUncertainty>,
}

/// One visited command and its whole original source words. Lexical values
/// stay independent of the Registry's conditional command selection.
struct TkSourceCommand<'a> {
    command: &'a SegmentedCommand,
    original_words: Option<Vec<NativeWord>>,
    registry_words:
        Option<tcl_compiler::registry_invocation::source_structure::OriginalRegistryWords>,
}

impl<'a> TkSourceCommand<'a> {
    fn capture(source: &str, analysis: &AnalysisResult, command: &'a SegmentedCommand) -> Self {
        let original_words = crate::original_context::CurrentSourceContext::capture(
            source, analysis,
        )
        .and_then(|current| {
            if command.is_partial || !command.word_views_aligned() {
                return None;
            }
            let image = analysis.retained_command_realm()?.original_source_image()?;
            let tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
                &tcl_lexer::SourceMap::from_image(image),
                current.config(),
                command,
            );
            tcl_compiler::registry_invocation::original_native_compiler_words(
                image,
                tokens.words(),
                command.argv.first()?.span.start(),
                tokens.native_lexer_config(current.config()),
            )
        });
        let registry_words = original_words.as_ref().and_then(|_| {
            tcl_compiler::registry_invocation::source_structure::source_registry_words(
                source, analysis, command,
            )
        });
        Self {
            command,
            original_words,
            registry_words,
        }
    }
}

impl std::ops::Deref for TkSourceCommand<'_> {
    type Target = SegmentedCommand;
    fn deref(&self) -> &Self::Target {
        self.command
    }
}

/// Analyse `source` into a conservative, static Tk UI model.
///
/// The caller supplies the resolved document `dialect` and its `registry` so
/// this function never guesses a command surface.  The returned root is
/// implicit; the model includes only constructor facts whose registry spec has
/// both `creates_instance_at` and `required_package == "Tk"`. One retained
/// source analysis uses the exact supplied profile, frozen command store and
/// its document grammar. These UI facts grant no runtime names, cells or edits.
#[must_use]
pub fn analyse_tk_ui(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
) -> TkUiModel {
    // naming.core.original-tk-source-context
    // docs/design/analysis/name-resolution-proofs/core-original-tk-source-context.md
    let retained = tk_source_analysis(source, dialect, registry);
    analyse_tk_ui_with_analysis(source, &retained)
}

/// Build a static Tk model from an actual document analysis. The complete
/// source image, lexer configuration and availability generation remain
/// attached; unavailable or stale analyses report uncertainty before walking.
/// This supplies no Native command, widget instance or execution entry.
#[must_use]
pub fn analyse_tk_ui_with_analysis(source: &str, retained: &AnalysisResult) -> TkUiModel {
    // naming.core.original-tk-source-context
    // docs/design/analysis/name-resolution-proofs/core-original-tk-source-context.md
    let Some(input) = retained.resolved_input.as_ref() else {
        return unavailable_tk_context();
    };
    if tcl_compiler::command_binding::body_report::current_analysis(source, retained).is_none() {
        return unavailable_tk_context();
    }
    let context = input.context_registry();
    let registry = context.commands();
    let tk_active = context.context().authoring_query().package("Tk").is_some()
        || source_requires_tk(source, retained);
    if !tk_active {
        return empty_tk_model();
    }
    let mut analysis = TkAnalysis::default();
    let tk_version = context
        .context()
        .placement_floor("Tk")
        .map(tcl_dialect::model::Version::as_str);

    visit_analysis_executable_commands(source, retained, &mut |command, _, region| {
        let command = TkSourceCommand::capture(source, retained, command);
        let Some(head) = tk_source_head(source, retained, &command) else {
            return false;
        };
        collect_tk_command(
            &command,
            &head,
            TkRegistryContext {
                registry: registry.facts(),
                source_analysis: retained,
            },
            Some(context.context().authoring_query()),
            tk_version,
            &mut analysis,
            region,
        );
        false
    });

    finish_tk_analysis(analysis)
}

fn empty_tk_model() -> TkUiModel {
    TkUiModel {
        schema_version: TK_UI_SCHEMA_VERSION,
        tk_active: false,
        root: None,
        widget_count: 0,
        widgets_truncated: 0,
        orphan_widgets: Vec::new(),
        uncertainties: Vec::new(),
        uncertainties_truncated: 0,
        geometry_conflicts: Vec::new(),
        document_uri: None,
        document_version: None,
        document_sha256: None,
    }
}

fn unavailable_tk_context() -> TkUiModel {
    let mut model = empty_tk_model();
    model.uncertainties.push(uncertainty(
        TkUncertaintyKind::SourceContextUnavailable,
        Span::new(0, 0),
        "Current source context is unavailable; widget facts could not be determined.",
    ));
    model
}

fn finish_tk_analysis(analysis: TkAnalysis) -> TkUiModel {
    let TkAnalysis {
        mut widgets,
        widgets_truncated,
        active_placements,
        geometry_conflicts,
        pending_widget_calls: _,
        pending_lifecycle: _,
        mut uncertainties,
    } = analysis;

    for placement in active_placements.values() {
        if let Some(container) = placement.placement.container.as_deref()
            && container != "."
            && !widgets.contains_key(container)
        {
            uncertainties.push(uncertainty(
                TkUncertaintyKind::UnknownGeometryContainer,
                placement.placement.source,
                format!(
                    "Geometry manager '{}' names an -in container '{container}' that is not statically constructed.",
                    placement.placement.manager
                ),
            ));
        }
    }

    for collected in active_placements.into_values() {
        if let Some(widget) = widgets.get_mut(&collected.widget) {
            if collected.placement.source.start < widget.source.command.start {
                uncertainties.push(uncertainty(
                    TkUncertaintyKind::WidgetLifecycleMutation,
                    collected.placement.source,
                    format!(
                        "Geometry evidence for '{}' predates the retained widget instance and is not applied to it.",
                        collected.widget
                    ),
                ));
                continue;
            }
            let mut placement = collected.placement;
            // A replacement/otherwise uncertain widget cannot acquire a
            // verified layout merely because its manager command itself
            // appears in a direct command region.
            if widget.certainty == TkFactCertainty::Potential {
                placement.certainty = TkFactCertainty::Potential;
            }
            widget.geometry = Some(placement);
        } else {
            uncertainties.push(uncertainty(
                TkUncertaintyKind::UnknownGeometryTarget,
                collected.placement.target,
                "The geometry manager targets no statically constructed widget.",
            ));
        }
    }

    let widget_count = widgets.len() + widgets_truncated + 1;
    let (root, orphan_widgets) = build_hierarchy(&widgets, &mut uncertainties);
    // Hierarchy construction can add unknown-parent abstentions, so cap only
    // after every analysis phase has contributed its records.  Capping before
    // this point would let orphan-heavy sources exceed the transport bound and
    // would under-report the omitted count.
    let uncertainties_truncated = cap_uncertainties(&mut uncertainties);
    TkUiModel {
        schema_version: TK_UI_SCHEMA_VERSION,
        tk_active: true,
        root: Some(root),
        widget_count,
        widgets_truncated,
        orphan_widgets,
        uncertainties,
        uncertainties_truncated,
        geometry_conflicts,
        document_uri: None,
        document_version: None,
        document_sha256: None,
    }
}

#[derive(Clone, Copy)]
struct TkRegistryContext<'a> {
    registry: FactView<'a>,
    source_analysis: &'a AnalysisResult,
}

fn collect_tk_command(
    command: &TkSourceCommand<'_>,
    resolved_head: &str,
    registry_context: TkRegistryContext<'_>,
    dialect: Option<SurfaceQuery<'_>>,
    tk_version: Option<&str>,
    analysis: &mut TkAnalysis,
    context: ExecutableContext,
) {
    let registry = registry_context.registry;
    let source_analysis = registry_context.source_analysis;
    collect_known_widget_mutation(
        command,
        resolved_head,
        registry,
        dialect,
        &mut analysis.widgets,
        &mut analysis.pending_widget_calls,
        &mut analysis.uncertainties,
        context,
    );
    let Some(spec) = registry.get(resolved_head) else {
        return;
    };
    if command.is_partial {
        analysis.uncertainties.push(uncertainty(
            TkUncertaintyKind::PartialCommand,
            command.span,
            "The command is syntactically incomplete.",
        ));
        return;
    }
    if !spec.available_for_version(tk_version) {
        return;
    }
    if spec.creates_instance_at.is_some() && spec.required_package == Some("Tk") {
        collect_widget(
            command,
            resolved_head,
            spec,
            dialect,
            tk_version,
            &mut analysis.widgets,
            &mut analysis.widgets_truncated,
            &mut analysis.uncertainties,
            context,
        );
        apply_pending_widget_calls(command, spec, registry, dialect, analysis);
        apply_pending_lifecycle(command, spec, analysis);
    }
    if spec.traits.contains(Traits::TK_GEOMETRY_MANAGER) {
        collect_placement(
            command,
            resolved_head,
            spec,
            dialect,
            tk_version,
            &analysis.widgets,
            &mut analysis.active_placements,
            &mut analysis.geometry_conflicts,
            &mut analysis.uncertainties,
            context,
        );
    }
    collect_registry_lifecycle_effect(
        command,
        resolved_head,
        spec,
        registry,
        source_analysis,
        analysis,
        context,
    );
}

// Serde's `skip_serializing_if` callback receives a shared reference even for
// `Copy` scalars, so this signature is constrained by the derive API.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(value: &usize) -> bool {
    *value == 0
}

fn cap_uncertainties(uncertainties: &mut Vec<TkUiUncertainty>) -> usize {
    let omitted = uncertainties.len().saturating_sub(MAX_TK_UI_UNCERTAINTIES);
    uncertainties.truncate(MAX_TK_UI_UNCERTAINTIES);
    omitted
}

/// A standalone UI-advice input. Its explicitly supplied profile and frozen
/// command store remain independent; a registry's display profile cannot
/// replace the supplied version or grammar.
fn tk_source_analysis(
    source: &str,
    profile: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
) -> AnalysisResult {
    let generation = tcl_registry::model::context_for_profile(profile);
    let context =
        std::sync::Arc::new(generation.with_command_store(registry.snapshot().shared_registry()));
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        LexerConfig::for_file_grammar(profile.grammar),
    );
    Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

/// Constructor/manager schema must preserve every written UI operand. A
/// captured or expanded effective prefix cannot borrow a widget path span.
/// Literal widget-method heads belong only to the UI source model's own paths.
fn tk_source_head(
    source: &str,
    analysis: &AnalysisResult,
    command: &TkSourceCommand<'_>,
) -> Option<String> {
    if let Some(words) = tcl_compiler::registry_invocation::source_structure::source_registry_words(
        source, analysis, command,
    ) {
        if words.origins().len() != command.argv.len()
            || words.origins().iter().enumerate().skip(1).any(|(ordinal, origin)| {
                !matches!(origin, tcl_compiler::registry_invocation::InvocationWordOrigin::Written(written) if *written == ordinal)
            }) {
            return None;
        }
        let context = analysis.resolved_input.as_ref()?.context_registry();
        return words.with_source_schema(&context, |schema| schema.canonical_command.to_owned());
    }
    let (head, _) = literal_word(command, 0)?;
    tcl_registry::tk_geometry::is_widget_path(&head).then_some(head)
}

fn source_requires_tk(source: &str, analysis: &AnalysisResult) -> bool {
    let Some(input) = analysis.resolved_input.as_ref() else {
        return false;
    };
    let context = input.context_registry();
    let available_tk = context
        .context()
        .placement_floor("Tk")
        .map(tcl_dialect::model::Version::as_str);
    let mut active = false;
    visit_analysis_executable_commands(source, analysis, &mut |command, _, region| {
        if region != ExecutableContext::Direct {
            return false;
        }
        let command = TkSourceCommand::capture(source, analysis, command);
        let Some(words) =
            tcl_compiler::registry_invocation::source_structure::source_registry_words(
                source, analysis, &command,
            )
        else {
            return false;
        };
        if tk_source_head(source, analysis, &command).is_none()
            || words.with_source_schema(&context, |schema| schema.semantics.analyser_hook)
                != Some(Some(AnalyserHookId::PackageRequire))
        {
            return false;
        }
        let exact = literal_word(&command, 2).is_some_and(|(word, _)| word == "-exact");
        let package_index = if exact { 3 } else { 2 };
        active = literal_word(&command, package_index).is_some_and(|(word, _)| word == "Tk")
            && tk_requirement_is_satisfied(&command, package_index + 1, exact, available_tk);
        active
    });
    active
}

fn tk_requirement_is_satisfied(
    command: &TkSourceCommand<'_>,
    requirement_start: usize,
    exact: bool,
    available_tk: Option<&str>,
) -> bool {
    let Some(available_tk) = available_tk else {
        return false;
    };
    let mut requirements = Vec::new();
    for index in requirement_start..command.texts.len() {
        let Some((requirement, _)) = literal_word(command, index) else {
            return false;
        };
        requirements.push(requirement);
    }
    if requirements.is_empty() {
        // `package require -exact Tk` is accepted by Tcl; without a version
        // there is no constraint for `-exact` to tighten.
        return true;
    }
    if exact {
        return requirements.len() == 1
            && tcl_dialect::version_satisfies(
                available_tk,
                &tcl_dialect::exact_requirement(&requirements[0]),
            );
    }
    requirements
        .iter()
        .any(|requirement| tcl_dialect::version_satisfies(available_tk, requirement))
}

// The collector carries one shared bounded model; grouping these mutable
// outputs would obscure which limit or fact each write affects.
#[allow(clippy::too_many_arguments)]
fn collect_widget(
    command: &TkSourceCommand<'_>,
    constructor: &str,
    spec: &CommandSpec,
    dialect: Option<SurfaceQuery<'_>>,
    tk_version: Option<&str>,
    widgets: &mut BTreeMap<String, CollectedWidget>,
    widgets_truncated: &mut usize,
    uncertainties: &mut Vec<TkUiUncertainty>,
    context: ExecutableContext,
) {
    let Some(path_index) = spec.creates_instance_at.map(usize::from) else {
        return;
    };
    let Some((path, path_span)) = literal_word(command, path_index + 1) else {
        uncertainties.push(uncertainty(
            TkUncertaintyKind::DynamicWidgetPath,
            command.span,
            "The Tk constructor's widget path is not a static literal.",
        ));
        return;
    };
    let Some(path_geometry) = tcl_registry::tk_geometry::widget_path_parent_depth(&path) else {
        uncertainties.push(uncertainty(
            TkUncertaintyKind::DynamicWidgetPath,
            path_span,
            "The Tk constructor's path is not a supported static widget path.",
        ));
        return;
    };
    if path_geometry.parent.is_none() || path_geometry.component_depth > MAX_TK_UI_PATH_DEPTH {
        uncertainties.push(uncertainty(
            TkUncertaintyKind::DynamicWidgetPath,
            path_span,
            "The Tk constructor's path is not a supported static widget path.",
        ));
        return;
    }
    if !widgets.contains_key(&path) && widgets.len() >= MAX_TK_UI_WIDGETS {
        *widgets_truncated += 1;
        if *widgets_truncated == 1 {
            uncertainties.push(uncertainty(
                TkUncertaintyKind::WidgetLimitReached,
                path_span,
                format!(
                    "The static Tk model retains at most {MAX_TK_UI_WIDGETS} widgets; additional constructor facts are counted but omitted."
                ),
            ));
        }
        return;
    }
    let option_specs = available_options(spec.options, dialect, spec.surface, tk_version);
    let options = literal_options(command, path_index + 2, &option_specs, uncertainties);
    let widget = CollectedWidget {
        constructor: constructor.to_owned(),
        options,
        source: TkWidgetSource {
            command: command.span.into(),
            path: path_span,
        },
        geometry: None,
        certainty: certainty_for_context(context),
    };
    record_potential_execution(context, command.span, "widget constructor", uncertainties);
    if widgets.insert(path.clone(), widget).is_some() {
        // A pathname can be destroyed and recreated, or a second constructor
        // can fail because the command already exists. Either way the final
        // runtime identity is not established by a path-only model. Do not
        // let a later geometry call be painted as a verified fact merely
        // because it happens to share this pathname.
        if let Some(replacement) = widgets.get_mut(&path) {
            replacement.certainty = TkFactCertainty::Potential;
        }
        uncertainties.push(uncertainty(
            TkUncertaintyKind::DuplicateWidgetPath,
            path_span,
            format!("More than one Tk constructor names the static path '{path}'."),
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_known_widget_mutation(
    command: &TkSourceCommand<'_>,
    resolved_head: &str,
    registry: FactView<'_>,
    dialect: Option<SurfaceQuery<'_>>,
    widgets: &mut BTreeMap<String, CollectedWidget>,
    pending_widget_calls: &mut BTreeMap<String, Vec<PendingWidgetCall>>,
    uncertainties: &mut Vec<TkUiUncertainty>,
    context: ExecutableContext,
) {
    let Some((method_name, _)) = literal_word(command, 1) else {
        return;
    };
    let argument_words = segmented_command_arguments(command);
    let Some(widget) = widgets.get(resolved_head) else {
        if context == ExecutableContext::PotentialBody
            && tcl_registry::tk_geometry::is_widget_path(resolved_head)
        {
            pending_widget_calls
                .entry(resolved_head.to_owned())
                .or_default()
                .push(PendingWidgetCall {
                    method: method_name,
                    arguments: argument_words
                        .iter()
                        .copied()
                        .map(PendingInvocationWord::from_registry)
                        .collect(),
                    source: command.span.into(),
                });
        }
        return;
    };
    let Some(constructor) = registry.get(&widget.constructor) else {
        return;
    };
    let Some(class) = constructor.object_class else {
        return;
    };
    let Some(invocation) = registry.resolve_structured_instance_invocation(
        class.class_name,
        InvocationWords::structured(InvocationWord::Literal(resolved_head), &argument_words),
        dialect,
    ) else {
        return;
    };
    if !invocation.semantics.mutator
        && !invocation
            .semantics
            .side_effects
            .lower_bound()
            .iter()
            .any(|effect| effect.writes)
    {
        return;
    }
    let path = resolved_head.to_owned();
    if let Some(widget) = widgets.get_mut(&path) {
        widget.certainty = TkFactCertainty::Potential;
    }
    uncertainties.push(uncertainty(
        TkUncertaintyKind::PostConstructorMutation,
        command.span,
        format!(
            "Widget '{path}' is changed by instance method '{method_name}'; the static model retains its earlier constructor facts."
        ),
    ));
}

fn apply_pending_widget_calls(
    command: &TkSourceCommand<'_>,
    constructor: &CommandSpec,
    registry: FactView<'_>,
    dialect: Option<SurfaceQuery<'_>>,
    analysis: &mut TkAnalysis,
) {
    let Some(path_index) = constructor.creates_instance_at.map(usize::from) else {
        return;
    };
    let Some((path, _)) = literal_word(command, path_index + 1) else {
        return;
    };
    let Some(class) = constructor.object_class else {
        return;
    };
    let Some(calls) = analysis.pending_widget_calls.get(&path) else {
        return;
    };
    let mut applied = Vec::new();
    for call in calls {
        let arguments: Vec<_> = call
            .arguments
            .iter()
            .map(PendingInvocationWord::as_registry)
            .collect();
        let Some(invocation) = registry.resolve_structured_instance_invocation(
            class.class_name,
            InvocationWords::structured(InvocationWord::Literal(&path), &arguments),
            dialect,
        ) else {
            continue;
        };
        if invocation.semantics.mutator
            || invocation
                .semantics
                .side_effects
                .lower_bound()
                .iter()
                .any(|effect| effect.writes)
        {
            applied.push(call.clone());
        }
    }
    if applied.is_empty() {
        return;
    }
    if let Some(widget) = analysis.widgets.get_mut(&path) {
        widget.certainty = TkFactCertainty::Potential;
    }
    for call in applied {
        analysis.uncertainties.push(uncertainty(
            TkUncertaintyKind::PostConstructorMutation,
            call.source,
            format!(
                "Widget '{path}' may later be changed by deferred instance method '{}'; constructor-only facts are not asserted as final.",
                call.method
            ),
        ));
    }
}

fn collect_registry_lifecycle_effect(
    command: &TkSourceCommand<'_>,
    resolved_head: &str,
    spec: &CommandSpec,
    registry: FactView<'_>,
    source_analysis: &AnalysisResult,
    analysis: &mut TkAnalysis,
    context: ExecutableContext,
) {
    let releases_geometry = spec.traits.contains(Traits::FIRE_AND_FORGET_TEARDOWN)
        && spec.required_package == Some("Tk");
    let possible_command_table_change =
        tcl_compiler::alias::command_table_transitions(registry, resolved_head, command.args())
            .touches_command_bindings();
    let selected = command
        .registry_words
        .as_ref()
        .and_then(|words| source_lifecycle_effects(words, source_analysis));
    let mut effects = match selected {
        Some(effects) => effects,
        None if releases_geometry || possible_command_table_change => SourceLifecycleEffects {
            operands: Vec::new(),
            unknown: true,
        },
        None => return,
    };
    if !releases_geometry && !possible_command_table_change && effects.operands.is_empty() {
        return;
    }

    let mut seen = BTreeSet::new();
    effects
        .operands
        .retain(|(_, source)| seen.insert((source.start, source.end)));
    for (path, source) in effects.operands {
        if !tcl_registry::tk_geometry::is_widget_path_or_root(&path) {
            continue;
        }
        let affected: Vec<String> = analysis
            .widgets
            .keys()
            .filter(|candidate| widget_is_within(candidate, &path))
            .cloned()
            .collect();
        if affected.is_empty() {
            if context == ExecutableContext::PotentialBody {
                analysis
                    .pending_lifecycle
                    .entry(path)
                    .or_default()
                    .push(source);
            }
            continue;
        }
        if context == ExecutableContext::Direct && releases_geometry {
            analysis
                .active_placements
                .retain(|candidate, _| !widget_is_within(candidate, &path));
        }
        for affected_path in affected {
            let Some(widget) = analysis.widgets.get_mut(&affected_path) else {
                continue;
            };
            widget.certainty = TkFactCertainty::Potential;
            analysis.uncertainties.push(uncertainty(
                TkUncertaintyKind::WidgetLifecycleMutation,
                source,
                format!(
                    "Widget '{affected_path}' is affected by a registry-declared destructive or command-table operation; its final lifetime is not asserted."
                ),
            ));
        }
    }
    if effects.unknown {
        let source = TkSourceSpan::from(command.span);
        if context == ExecutableContext::Direct {
            for widget in analysis.widgets.values_mut() {
                widget.certainty = TkFactCertainty::Potential;
            }
        } else {
            analysis
                .pending_lifecycle
                .entry(".".to_owned())
                .or_default()
                .push(source);
        }
        analysis.uncertainties.push(uncertainty(
            TkUncertaintyKind::WidgetLifecycleMutation,
            source,
            "A Registry-described lifecycle effect has unavailable original operand ownership; affected widget names are unknown.",
        ));
    }
}

#[derive(Default)]
struct SourceLifecycleEffects {
    operands: Vec<(String, TkSourceSpan)>,
    unknown: bool,
}

fn source_lifecycle_effects(
    words: &tcl_compiler::registry_invocation::source_structure::OriginalRegistryWords,
    source_analysis: &AnalysisResult,
) -> Option<SourceLifecycleEffects> {
    let input = source_analysis.resolved_input.as_ref()?;
    let context = input.context_registry();
    let original_head = words.head_source()?.word()?;
    if !words.matches_source(original_head.image(), input.lexer_config()) {
        return None;
    }
    words.with_source_schema(&context, |schema| {
        let transitions = schema.state_transitions();
        let mut effects = SourceLifecycleEffects::default();
        if transitions.widens(tcl_registry::StateTransitionDomain::CommandBindings) {
            effects.unknown = true;
        }
        for binding in transitions.command_bindings() {
            use tcl_registry::CommandBindingTransition as Binding;
            match binding {
                Binding::Move { from, .. } => {
                    if let Some(operand) = source_lifecycle_operand(words, from) {
                        effects.operands.push(operand);
                    } else {
                        effects.unknown = true;
                    }
                }
                Binding::Delete { interpreter, name } => {
                    match interpreter {
                        None => {}
                        Some(subject) => match subject.literal() {
                            Some("") => {}
                            Some(_) => continue,
                            None => {
                                effects.unknown = true;
                                continue;
                            }
                        },
                    }
                    if let Some(operand) = source_lifecycle_operand(words, name) {
                        effects.operands.push(operand);
                    } else {
                        effects.unknown = true;
                    }
                }
                Binding::Alias {
                    source_interpreter,
                    alias,
                    ..
                } => match source_interpreter.literal() {
                    Some("") => {
                        if let Some(operand) = source_lifecycle_operand(words, alias) {
                            effects.operands.push(operand);
                        } else {
                            effects.unknown = true;
                        }
                    }
                    Some(_) => {}
                    None => effects.unknown = true,
                },
                Binding::Unknown { .. } => effects.unknown = true,
                Binding::Define { .. } => {}
            }
        }
        let descriptor = schema.authored_source_descriptors().command;
        let selected_tk_teardown = descriptor.required_package == Some("Tk")
            && descriptor.traits.contains(Traits::FIRE_AND_FORGET_TEARDOWN);
        if selected_tk_teardown {
            let Some(layout) = schema.authored_source_teardown_arguments() else {
                effects.unknown = true;
                return effects;
            };
            for ordinal in layout.arguments {
                if let Some(operand) = source_lifecycle_word(words, ordinal) {
                    effects.operands.push(operand);
                } else {
                    effects.unknown = true;
                }
            }
        }
        effects
    })
}

fn source_lifecycle_operand(
    words: &tcl_compiler::registry_invocation::source_structure::OriginalRegistryWords,
    subject: &tcl_registry::TransitionSubject,
) -> Option<(String, TkSourceSpan)> {
    source_lifecycle_word(words, subject.argument_index()?)
}

fn source_lifecycle_word(
    words: &tcl_compiler::registry_invocation::source_structure::OriginalRegistryWords,
    ordinal: usize,
) -> Option<(String, TkSourceSpan)> {
    let word = words.original_argument_word(ordinal)?;
    let value = tcl_syntax::word_rules::original_static_word_unicode_value(word)?;
    Some((String::from_utf8(value).ok()?, word.span().into()))
}

fn apply_pending_lifecycle(
    command: &TkSourceCommand<'_>,
    constructor: &CommandSpec,
    analysis: &mut TkAnalysis,
) {
    let Some(path_index) = constructor.creates_instance_at.map(usize::from) else {
        return;
    };
    let Some((path, _)) = literal_word(command, path_index + 1) else {
        return;
    };
    let sources: Vec<TkSourceSpan> = analysis
        .pending_lifecycle
        .iter()
        .filter(|(ancestor, _)| widget_is_within(&path, ancestor))
        .flat_map(|(_, sources)| sources.iter().copied())
        .collect();
    if sources.is_empty() {
        return;
    }
    if let Some(widget) = analysis.widgets.get_mut(&path) {
        widget.certainty = TkFactCertainty::Potential;
    }
    for source in sources {
        analysis.uncertainties.push(uncertainty(
            TkUncertaintyKind::WidgetLifecycleMutation,
            source,
            format!(
                "Widget '{path}' may later be destroyed or rebound by deferred code; its final lifetime is not asserted."
            ),
        ));
    }
}

// Placement is one ordered state transition over the live manager domain;
// keep conflict invalidation beside the registry-derived placement facts.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn collect_placement(
    command: &TkSourceCommand<'_>,
    manager: &str,
    spec: &CommandSpec,
    dialect: Option<SurfaceQuery<'_>>,
    tk_version: Option<&str>,
    widgets: &BTreeMap<String, CollectedWidget>,
    active: &mut BTreeMap<String, CollectedPlacement>,
    conflicts: &mut Vec<TkGeometryConflict>,
    uncertainties: &mut Vec<TkUiUncertainty>,
    context: ExecutableContext,
) {
    let Some(geometry_spec) = spec.tk_geometry else {
        uncertainties.push(uncertainty(
            TkUncertaintyKind::UnsupportedGeometryForm,
            command.span,
            "The registry marks this as a geometry manager but supplies no geometry descriptor.",
        ));
        return;
    };
    let Some((first_word, first_target)) = literal_word(command, 1) else {
        uncertainties.push(uncertainty(
            if command.args().is_empty() {
                TkUncertaintyKind::UnsupportedGeometryForm
            } else {
                TkUncertaintyKind::DynamicGeometryTarget
            },
            command.span,
            "The geometry manager is not in a supported direct literal-target form.",
        ));
        return;
    };

    let subcommand = spec
        .resolve_subcommand_word(&first_word, dialect, tk_version, None)
        .unique()
        .and_then(|canonical| spec.subcommands.iter().find(|sub| sub.name == canonical));
    if let Some(subcommand) = subcommand
        && geometry_spec.release_subcommands.contains(&subcommand.name)
    {
        if context == ExecutableContext::Direct {
            for index in 2..command.texts.len() {
                if let Some((path, _)) = literal_word(command, index)
                    && tcl_registry::tk_geometry::is_widget_path(&path)
                {
                    active.remove(&path);
                }
            }
        }
        record_potential_execution(context, command.span, "geometry release", uncertainties);
        return;
    }

    let (target_start, raw_option_specs, option_parent_dialects, first_path, first_target) =
        if geometry_spec.direct_form && tcl_registry::tk_geometry::is_widget_path(&first_word) {
            (1, spec.options, spec.surface, first_word, first_target)
        } else if let Some(subcommand) = subcommand
            && geometry_spec.placement_subcommand == Some(subcommand.name)
        {
            let Some((path, target)) = literal_word(command, 2) else {
                uncertainties.push(uncertainty(
                    TkUncertaintyKind::DynamicGeometryTarget,
                    command.span,
                    "The geometry placement subcommand has no static literal target.",
                ));
                return;
            };
            (
                2,
                subcommand.options,
                subcommand.surface.or(spec.surface),
                path,
                target,
            )
        } else if subcommand.is_some() {
            // A registry-known query/container-configuration form is not a
            // placement and introduces no uncertainty.
            return;
        } else {
            uncertainties.push(uncertainty(
                TkUncertaintyKind::UnsupportedGeometryForm,
                first_target,
                "This geometry-manager form does not place a widget.",
            ));
            return;
        };
    let option_specs = available_options(
        raw_option_specs,
        dialect,
        option_parent_dialects,
        tk_version,
    );
    if !tcl_registry::tk_geometry::is_widget_path(&first_path) {
        uncertainties.push(uncertainty(
            TkUncertaintyKind::UnsupportedGeometryForm,
            first_target,
            "The geometry manager target is not a supported widget path.",
        ));
        return;
    }
    let mut targets = vec![(first_path, first_target)];
    let mut index = target_start + 1;
    while index < command.argv.len() {
        let Some((path, target)) = literal_word(command, index) else {
            uncertainties.push(uncertainty(
                TkUncertaintyKind::DynamicGeometryTarget,
                command
                    .argv
                    .get(index)
                    .map_or(command.span, |token| token.span),
                "A geometry-manager target is not a static literal.",
            ));
            index += 1;
            continue;
        };
        if declared_option(&path, &option_specs).is_some() {
            break;
        }
        if !tcl_registry::tk_geometry::is_widget_path(&path) {
            uncertainties.push(uncertainty(
                TkUncertaintyKind::UnsupportedGeometryForm,
                target,
                "The geometry manager is not in a supported direct widget-target form.",
            ));
            return;
        }
        targets.push((path, target));
        index += 1;
    }
    let options = literal_options(command, index, &option_specs, uncertainties);
    for (path, target) in targets {
        let container = effective_geometry_container(
            command,
            index,
            &path,
            geometry_spec.container_option,
            &option_specs,
            &options,
            uncertainties,
        );
        let collected = CollectedPlacement {
            widget: path,
            placement: TkGeometryPlacement {
                manager: manager.to_owned(),
                options: options.clone(),
                source: command.span.into(),
                target,
                container,
                certainty: certainty_for_context(context),
            },
            container_policy: geometry_spec.container_policy,
        };
        record_geometry_placement(collected, active, conflicts, widgets);
    }
    record_potential_execution(context, command.span, "geometry placement", uncertainties);
}

fn record_geometry_placement(
    collected: CollectedPlacement,
    active: &mut BTreeMap<String, CollectedPlacement>,
    conflicts: &mut Vec<TkGeometryConflict>,
    widgets: &BTreeMap<String, CollectedWidget>,
) {
    // Potential callbacks do not overwrite proven direct state. They remain
    // visible when they are the only placement fact, but cannot manufacture a
    // definite manager conflict.
    if collected.placement.certainty == TkFactCertainty::Potential {
        active.entry(collected.widget.clone()).or_insert(collected);
        return;
    }

    // Tk_ManageGeometry first releases this content window from its previous
    // manager, so a sole widget can switch pack -> grid without conflict.
    active.remove(&collected.widget);
    if collected.container_policy == TkGeometryContainerPolicy::Exclusive
        && let Some(container) = collected.placement.container.as_deref()
        && let Some(other) = active.values().find(|other| {
            other.container_policy == TkGeometryContainerPolicy::Exclusive
                && other.placement.certainty == TkFactCertainty::Certain
                && other.placement.container.as_deref() == Some(container)
                && other.placement.manager != collected.placement.manager
        })
    {
        let mut managers = vec![
            other.placement.manager.clone(),
            collected.placement.manager.clone(),
        ];
        managers.sort();
        managers.dedup();
        let conflict = TkGeometryConflict {
            container: container.to_owned(),
            managers,
            placements: vec![
                TkGeometryConflictPlacement {
                    widget: other.widget.clone(),
                    manager: other.placement.manager.clone(),
                    source: other.placement.source,
                },
                TkGeometryConflictPlacement {
                    widget: collected.widget.clone(),
                    manager: collected.placement.manager.clone(),
                    source: collected.placement.source,
                },
            ],
        };
        // Decide certainty at the point the rejected placement occurs. A
        // later destroy/recreate changes the final UI, but cannot erase an
        // error that already stopped this execution path.
        if geometry_conflict_is_live(&conflict, widgets) {
            conflicts.push(conflict);
        }
        // The attempted placement fails; do not claim the container.
        return;
    }
    active.insert(collected.widget.clone(), collected);
}

fn certainty_for_context(context: ExecutableContext) -> TkFactCertainty {
    match context {
        ExecutableContext::Direct => TkFactCertainty::Certain,
        ExecutableContext::PotentialBody => TkFactCertainty::Potential,
    }
}

fn record_potential_execution(
    context: ExecutableContext,
    source: Span,
    fact: &str,
    uncertainties: &mut Vec<TkUiUncertainty>,
) {
    if context == ExecutableContext::PotentialBody {
        uncertainties.push(uncertainty(
            TkUncertaintyKind::PotentialExecution,
            source,
            format!("This {fact} is inside a body whose execution is not statically proven."),
        ));
    }
}

fn effective_geometry_container(
    command: &TkSourceCommand<'_>,
    option_start: usize,
    target: &str,
    container_option: Option<&str>,
    option_specs: &[OptionSpec],
    options: &BTreeMap<String, TkLiteralOption>,
    uncertainties: &mut Vec<TkUiUncertainty>,
) -> Option<String> {
    let parent =
        tcl_registry::tk_geometry::widget_path_parent_depth(target).and_then(|path| path.parent)?;
    let Some(container_option) = container_option else {
        return Some(parent.to_owned());
    };
    let option_was_written = (option_start..command.argv.len()).any(|index| {
        literal_word(command, index).is_some_and(|(word, _)| {
            declared_option(&word, option_specs)
                .is_some_and(|option| option.name == container_option)
        })
    });
    if !option_was_written {
        return Some(parent.to_owned());
    }
    let value = options.get(container_option)?;
    if tcl_registry::tk_geometry::is_widget_path_or_root(&value.value) {
        Some(value.value.clone())
    } else {
        uncertainties.push(uncertainty(
            TkUncertaintyKind::DynamicGeometryContainer,
            value.source,
            format!(
                "Geometry option '{container_option}' does not name a supported static container."
            ),
        ));
        None
    }
}

fn literal_options(
    command: &TkSourceCommand<'_>,
    start: usize,
    specs: &[OptionSpec],
    uncertainties: &mut Vec<TkUiUncertainty>,
) -> BTreeMap<String, TkLiteralOption> {
    let mut result = BTreeMap::new();
    let mut index = start;
    while index < command.argv.len() {
        let Some((word, option_source)) = literal_word(command, index) else {
            index += 1;
            continue;
        };
        let Some(option) = declared_option(&word, specs) else {
            index += 1;
            continue;
        };
        if !option.takes_value() {
            result.insert(
                option.name.to_owned(),
                TkLiteralOption {
                    value: "true".to_owned(),
                    source: option_source,
                },
            );
            index += 1;
            continue;
        }
        let Some((value, source)) = literal_word(command, index + 1) else {
            uncertainties.push(uncertainty(
                TkUncertaintyKind::NonLiteralOption,
                option_source,
                format!(
                    "The value of option '{}' is not a static literal.",
                    option.name
                ),
            ));
            index += 2;
            continue;
        };
        result.insert(option.name.to_owned(), TkLiteralOption { value, source });
        index += 2;
    }
    result
}

fn available_options(
    specs: &[OptionSpec],
    dialect: Option<SurfaceQuery<'_>>,
    parent_surface: Option<&'static [SpecSurface]>,
    package_version: Option<&str>,
) -> Vec<OptionSpec> {
    specs
        .iter()
        .filter(|option| option.supports_dialect(dialect, parent_surface))
        .filter(|option| option.available_for_version(package_version))
        .cloned()
        .collect()
}

fn declared_option<'a>(word: &str, specs: &'a [OptionSpec]) -> Option<&'a OptionSpec> {
    resolve_option_prefix(specs, word)
}

fn literal_word(command: &TkSourceCommand<'_>, index: usize) -> Option<(String, TkSourceSpan)> {
    let word = command.original_words.as_ref()?.get(index)?;
    if word.group().expand {
        return None;
    }
    let value = tcl_syntax::word_rules::original_static_word_unicode_value(word)?;
    Some((String::from_utf8(value).ok()?, word.span().into()))
}

fn widget_is_within(candidate: &str, ancestor: &str) -> bool {
    tcl_registry::tk_geometry::widget_path_is_within(candidate, ancestor)
}

fn uncertainty(
    kind: TkUncertaintyKind,
    source: impl Into<TkSourceSpan>,
    message: impl Into<String>,
) -> TkUiUncertainty {
    TkUiUncertainty {
        kind,
        source: source.into(),
        message: message.into(),
    }
}

fn geometry_conflict_is_live(
    conflict: &TkGeometryConflict,
    widgets: &BTreeMap<String, CollectedWidget>,
) -> bool {
    let conflict_at = conflict
        .placements
        .iter()
        .map(|placement| placement.source.start)
        .max()
        .unwrap_or_default();
    let container_is_certain = conflict.container == "."
        || widgets.get(&conflict.container).is_some_and(|owner| {
            owner.certainty == TkFactCertainty::Certain && owner.source.command.start < conflict_at
        });
    container_is_certain
        && conflict.placements.iter().all(|placement| {
            widgets.get(&placement.widget).is_some_and(|widget| {
                widget.certainty == TkFactCertainty::Certain
                    && widget.source.command.start < placement.source.start
            })
        })
}

fn build_hierarchy(
    widgets: &BTreeMap<String, CollectedWidget>,
    uncertainties: &mut Vec<TkUiUncertainty>,
) -> (TkWidget, Vec<TkWidget>) {
    let paths: BTreeSet<String> = widgets.keys().cloned().collect();
    let mut children = BTreeMap::<String, Vec<String>>::new();
    let mut orphan_roots: Vec<String> = Vec::new();
    for path in &paths {
        let Some(path_geometry) = tcl_registry::tk_geometry::widget_path_parent_depth(path) else {
            if let Some(widget) = widgets.get(path) {
                uncertainties.push(uncertainty(
                    TkUncertaintyKind::DynamicWidgetPath,
                    widget.source.path,
                    "The collected Tk widget path is not a supported static pathname.",
                ));
            }
            continue;
        };
        let Some(parent) = path_geometry.parent else {
            if let Some(widget) = widgets.get(path) {
                uncertainties.push(uncertainty(
                    TkUncertaintyKind::DynamicWidgetPath,
                    widget.source.path,
                    "The implicit Tk root cannot be a constructed widget path.",
                ));
            }
            continue;
        };
        if parent == "." || paths.contains(parent) {
            children
                .entry(parent.to_owned())
                .or_default()
                .push(path.clone());
        } else {
            let widget = widgets.get(path).expect("path originates in widgets");
            uncertainties.push(uncertainty(
                TkUncertaintyKind::UnknownWidgetParent,
                widget.source.path,
                format!("Widget path '{path}' has no statically constructed parent '{parent}'."),
            ));
            // A missing ancestor makes every descendant's immediate parent
            // missing too. Keep only the highest orphan root: `build_widget`
            // already includes its statically known descendants, and exposing
            // each nested orphan separately would duplicate them in the JSON
            // model and the webview tree.
            if !orphan_roots.iter().any(|root| widget_is_within(path, root)) {
                orphan_roots.push(path.clone());
            }
        }
    }
    let mut root = implicit_root();
    root.children = children
        .get(".")
        .into_iter()
        .flatten()
        .filter_map(|child| build_widget(child, widgets, &children))
        .collect();
    let orphan_widgets = orphan_roots
        .iter()
        .filter_map(|path| build_widget(path, widgets, &children))
        .collect();
    (root, orphan_widgets)
}

fn build_widget(
    path: &str,
    widgets: &BTreeMap<String, CollectedWidget>,
    children: &BTreeMap<String, Vec<String>>,
) -> Option<TkWidget> {
    let widget = widgets.get(path)?;
    let source_parent_path = tcl_registry::tk_geometry::widget_path_parent_depth(path)?
        .parent
        .map(str::to_owned);
    Some(TkWidget {
        path: path.to_owned(),
        source_parent_path,
        constructor: widget.constructor.clone(),
        options: widget.options.clone(),
        geometry: widget.geometry.clone(),
        children: children
            .get(path)
            .into_iter()
            .flatten()
            .filter_map(|child| build_widget(child, widgets, children))
            .collect(),
        source: widget.source.clone(),
        certainty: widget.certainty,
    })
}

fn implicit_root() -> TkWidget {
    TkWidget {
        path: ".".to_owned(),
        source_parent_path: None,
        constructor: "root".to_owned(),
        options: BTreeMap::new(),
        geometry: None,
        children: Vec::new(),
        source: TkWidgetSource {
            command: TkSourceSpan { start: 0, end: 0 },
            path: TkSourceSpan { start: 0, end: 0 },
        },
        certainty: TkFactCertainty::Certain,
    }
}
