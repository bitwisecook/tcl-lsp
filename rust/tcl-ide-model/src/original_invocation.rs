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

//! Readonly Registry advice with each effective operand's original producer.

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_registry::InvocationArguments;
use tcl_registry::facts::FactView;

// Explicit callback signatures keep all schema borrow lifetimes independent.
pub(crate) fn schema_script_arguments(
    schema: &tcl_registry::ResolvedInvocation<'_, '_>,
) -> Option<Vec<usize>> {
    schema.authored_source_script_arguments()
}

#[must_use]
pub fn schema_format_arguments(
    schema: &tcl_registry::ResolvedInvocation<'_, '_>,
) -> Option<Vec<tcl_registry::FormatStringArg>> {
    schema.authored_source_format_arguments()
}

#[must_use]
pub fn schema_clause_plan(
    schema: &tcl_registry::ResolvedInvocation<'_, '_>,
) -> Option<tcl_registry::ClausePlan> {
    schema.clause_plan()
}

#[must_use]
pub fn schema_argument_roles(
    schema: &tcl_registry::ResolvedInvocation<'_, '_>,
) -> Option<Vec<(usize, tcl_registry::ArgRole)>> {
    schema.arg_roles()
}

#[derive(Clone)]
pub struct OriginalOperandSource {
    pub span: tcl_lexer::Span,
    pub input: Option<tcl_binding::signature_scan::scope::SignatureSourceNameInput>,
    pub word: Option<tcl_lexer::NativeWord>,
}

use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
pub use tcl_binding::registry_invocation::source_structure::OriginalRegistrySource;

pub struct OriginalRegistryWords {
    pub command: String,
    pub dialect: Option<tcl_native_model::InvocationDialect>,
    pub arguments: Vec<tcl_binding::registry_invocation::EffectiveInvocationWord>,
    pub operands: Vec<Option<OriginalOperandSource>>,
    pub origins: Vec<tcl_binding::registry_invocation::InvocationWordOrigin>,
    pub roles: Option<Vec<(usize, tcl_registry::ArgRole)>>,
    pub source: OriginalRegistrySource,
    structure: tcl_binding::registry_invocation::source_structure::OriginalRegistryWords,
}

impl OriginalRegistryWords {
    /// Compiler-owned written head geometry, independent of the resolved target.
    #[must_use]
    pub fn head_source(
        &self,
    ) -> Option<&tcl_binding::registry_invocation::source_structure::OriginalOperandSource> {
        self.structure.head_source()
    }

    pub fn decoded_lambda_formatting_body(
        &self,
        input: &tcl_model::input::ResolvedAnalysisInput,
        realm: &tcl_binding::realm::CommandBindingRealm,
        parent: &tcl_lexer::NativeWord,
    ) -> Option<tcl_binding::lambda_literal::OriginalDecodedLambdaFormattingBody> {
        tcl_binding::lambda_literal::OriginalDecodedLambdaFormattingBody::capture(
            &self.structure,
            input,
            realm,
            parent,
        )
    }

    /// Same Compiler-owned source schema; no text head or argv reconstruction.
    pub fn with_source_schema<'r, T>(
        &'r self,
        context: &'r tcl_registry::model::ContextRegistry,
        project: impl FnOnce(&tcl_registry::ResolvedInvocation<'r, '_>) -> T,
    ) -> Option<T> {
        self.structure.with_source_schema(context, project)
    }

    /// Shared original Body/case grammar, independently of runtime entry.
    #[must_use]
    pub fn source_script_bodies(
        &self,
        context: &tcl_registry::model::ContextRegistry,
    ) -> Vec<tcl_binding::registry_invocation::OriginalSourceScriptBody> {
        self.source_script_bodies_for(
            context,
            tcl_binding::registry_invocation::OriginalSourceScriptPurpose::Syntax,
        )
    }

    /// Same source inventory, with its consumer's explicit syntax/evaluation purpose.
    #[must_use]
    pub fn source_script_bodies_for(
        &self,
        context: &tcl_registry::model::ContextRegistry,
        purpose: tcl_binding::registry_invocation::OriginalSourceScriptPurpose,
    ) -> Vec<tcl_binding::registry_invocation::OriginalSourceScriptBody> {
        self.structure.source_script_bodies_for(context, purpose)
    }

    /// Same Compiler-owned original expression command regions and input.
    pub(crate) fn source_expression_script_bodies(
        &self,
        input: &tcl_model::input::ResolvedAnalysisInput,
    ) -> Option<Vec<tcl_binding::registry_invocation::OriginalSourceScriptBody>> {
        self.structure.source_expression_script_bodies(input)
    }

    /// Independent Compiler-owned check of the original argument lookup boundary.
    #[must_use]
    pub fn operands_preserve_source_lookup(&self) -> bool {
        self.structure.operands_preserve_source_lookup()
    }

    /// Select an effective argument from its own written producer. Expanded
    /// children require their independent original extent; a captured prefix
    /// cannot acquire the cursor's source position.
    pub fn active_argument_at(&self, written: usize, cursor: u32) -> Option<u32> {
        use tcl_binding::registry_invocation::InvocationWordOrigin;
        let mut selected = None;
        for (ordinal, origin) in self.origins.iter().enumerate().skip(1) {
            let matches = match origin {
                InvocationWordOrigin::Written(index) => *index == written,
                InvocationWordOrigin::ExpandedElement { written: index, .. } => {
                    *index == written
                        && self
                            .operands
                            .get(ordinal - 1)
                            .and_then(Option::as_ref)
                            .is_some_and(|operand| {
                                operand.span.start() <= cursor && cursor <= operand.span.end()
                            })
                }
                InvocationWordOrigin::BindingPrefix(_) | InvocationWordOrigin::ResolvedHead => {
                    false
                }
            };
            if matches && selected.replace(u32::try_from(ordinal - 1).ok()?).is_some() {
                return None;
            }
        }
        selected
    }
}

/// Map a procedure argument through the same original expansion and captured
/// prefix geometry used by Registry advice. This issues only a cursor ordinal.
#[must_use]
pub fn effective_argument_at(
    tokens: &tcl_binding::command_binding::ir::CommandTokens,
    effective: &tcl_binding::registry_invocation::EffectiveCommandWords,
    written: usize,
    cursor: u32,
) -> Option<u32> {
    use tcl_binding::registry_invocation::InvocationWordOrigin;
    let binding = tokens.source_binding()?;
    let arguments = tcl_binding::registry_invocation::frozen_argument_words(tokens, effective);
    let words = arguments
        .iter()
        .map(|word| word.as_registry_word())
        .collect::<Vec<_>>();
    InvocationArguments::structured(&words).exact_argv_len()?;
    if effective.origins.len() != arguments.len().checked_add(1)? {
        return None;
    }
    let mut selected = None;
    for (ordinal, origin) in effective.origins.iter().enumerate().skip(1) {
        let matches = match origin {
            InvocationWordOrigin::Written(index) => *index == written,
            InvocationWordOrigin::ExpandedElement {
                written: index,
                element,
            } => {
                let parent = binding.original_written_name_input(tokens, *index)?;
                let children = parent.original_list_elements_with_source_spans()?;
                let (input, span) = children.get(*element)?;
                if arguments.get(ordinal - 1)?.literal_bytes()? != input.bytes() {
                    return None;
                }
                *index == written
                    && span.is_some_and(|span| span.start() <= cursor && cursor <= span.end())
            }
            InvocationWordOrigin::BindingPrefix(_) | InvocationWordOrigin::ResolvedHead => false,
        };
        if matches && selected.replace(u32::try_from(ordinal - 1).ok()?).is_some() {
            return None;
        }
    }
    selected
}

pub(crate) fn from_source_words(
    words: tcl_binding::registry_invocation::source_structure::OriginalRegistryWords,
) -> OriginalRegistryWords {
    OriginalRegistryWords {
        command: words.command().to_owned(),
        dialect: words.dialect(),
        arguments: words.arguments().to_vec(),
        operands: words
            .operands()
            .iter()
            .map(|operand| {
                operand.as_ref().map(|operand| OriginalOperandSource {
                    span: operand.span(),
                    input: operand
                        .input()
                        .filter(|input| {
                            matches!(
                                input,
                                tcl_binding::signature_scan::scope::SignatureSourceNameInput::OriginalWord(_)
                                    | tcl_binding::signature_scan::scope::SignatureSourceNameInput::OriginalValue(_)
                            )
                        })
                        .cloned(),
                    word: operand.word().cloned(),
                })
            })
            .collect(),
        origins: words.origins().to_vec(),
        roles: words.roles().map(<[_]>::to_vec),
        source: words.source().clone(),
        structure: words,
    }
}

/// Thin adapter over the shared Compiler source argv/role owner.
pub(crate) fn selected_registry_words(
    source: &str,
    analysis: &AnalysisResult,
    segment: &tcl_source::segment::SegmentedCommand,
    registry: FactView<'_>,
) -> Option<OriginalRegistryWords> {
    tcl_binding::registry_invocation::source_structure::selected_registry_words(
        source, analysis, segment, registry,
    )
    .map(from_source_words)
}

/// Same shared argv projection in a retained decoded-lambda source phase.
pub fn decoded_lambda_registry_words(
    phase: &tcl_binding::lambda_literal::OriginalDecodedLambdaFormattingBody,
    segment: &tcl_source::segment::SegmentedCommand,
    input: &tcl_model::input::ResolvedAnalysisInput,
) -> Option<OriginalRegistryWords> {
    phase.words(segment, input).map(from_source_words)
}

pub fn conditional_lambda_registry_words(
    phase: &tcl_binding::command_binding::OriginalConditionalLambdaFormattingBody,
    segment: &tcl_source::segment::SegmentedCommand,
    input: &tcl_model::input::ResolvedAnalysisInput,
) -> Option<OriginalRegistryWords> {
    phase.words(segment, input).map(from_source_words)
}

/// Shared candidate-only structure, retaining all conditional applicability.
pub fn source_registry_words(
    source: &str,
    analysis: &AnalysisResult,
    segment: &tcl_source::segment::SegmentedCommand,
) -> Option<OriginalRegistryWords> {
    tcl_binding::registry_invocation::source_structure::source_registry_words(
        source, analysis, segment,
    )
    .map(from_source_words)
}

/// Preserve the Compiler's actual enclosing closed-document source receipt.
pub fn source_registry_words_in_definition_body(
    source: &str,
    analysis: &AnalysisResult,
    segment: &tcl_source::segment::SegmentedCommand,
    parent: &tcl_binding::registry_invocation::OriginalSourceScriptBody,
) -> Option<OriginalRegistryWords> {
    tcl_binding::registry_invocation::source_structure::source_registry_words_in_definition_body(
        source, analysis, segment, parent,
    )
    .map(from_source_words)
}

/// Original list-built prefix syntax; every source and context premise stays
/// owned by the Compiler's deferred parent and complete builder receipts.
pub fn source_produced_command_prefix_words(
    source: &str,
    analysis: &AnalysisResult,
    producer: &tcl_source::segment::SegmentedCommand,
) -> Option<OriginalRegistryWords> {
    tcl_binding::registry_invocation::source_structure::source_produced_command_prefix_words(
        source, analysis, producer,
    )
    .map(from_source_words)
}

/// Shared hosted source selector; no Native recipe or installer context donor.
pub fn selected_vendor_registry_words_at(
    source: &str,
    analysis: &AnalysisResult,
    cursor: u32,
) -> Option<(
    tcl_binding::registry_invocation::OriginalConditionalVendorRegistryMetadata,
    tcl_source::segment::SegmentedCommand,
)> {
    tcl_binding::registry_invocation::source_structure::selected_vendor_registry_words_at(
        source, analysis, cursor,
    )
}

/// Available Registry source advice at authentic full command vectors. The
/// traversal enters independently retained script/body roles and every written
/// command substitution, so a command still being typed inside one is found;
/// omitted unknown commands do not imply complete execution or reference coverage.
pub fn registry_commands_in_source(
    source: &str,
    analysis: &AnalysisResult,
) -> Option<Vec<(tcl_source::segment::SegmentedCommand, OriginalRegistryWords)>> {
    let walk = crate::source_walk::FrameWalk::new(source, analysis)?;
    let selector = RegistrySourceWalk {
        source,
        analysis,
        walk,
    };
    let mut out = Vec::new();
    selector.in_region(source, 0, 0, &mut out);
    out.sort_by_key(|(command, _)| command.span.start());
    out.dedup_by_key(|(command, _)| command.span.start());
    Some(out)
}
struct RegistrySourceWalk<'a> {
    source: &'a str,
    analysis: &'a AnalysisResult,
    walk: crate::source_walk::FrameWalk<'a>,
}
impl RegistrySourceWalk<'_> {
    fn in_region(
        &self,
        text: &str,
        base: u32,
        depth: u32,
        out: &mut Vec<(tcl_source::segment::SegmentedCommand, OriginalRegistryWords)>,
    ) {
        if crate::dispatch_regions::MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) {
            return;
        }
        for command in if depth == 0 {
            self.walk.segment_document(text)
        } else {
            self.walk.segment_nested(text, base)
        } {
            let regions = self
                .walk
                .same_frame_regions(self.source, &command)
                .into_iter()
                .chain(self.walk.frame_shifted_regions(self.source, &command))
                .chain(
                    self.walk
                        .command_substitution_regions(self.source, &command),
                )
                .collect::<std::collections::BTreeSet<_>>();
            for (start, end) in regions {
                let Ok(start_offset) = u32::try_from(start) else {
                    continue;
                };
                if let Some(text) = self.source.get(start..end) {
                    self.in_region(text, start_offset, depth + 1, out);
                }
            }
            if let Some(words) = source_registry_words(self.source, self.analysis, &command) {
                out.push((command, words));
            }
        }
    }
}

/// Conditional value assistance under the document's complete retained input.
pub fn source_compilation_unit(
    source: &str,
    analysis: &tcl_diagnostics::analyser::AnalysisResult,
    registry: tcl_registry::facts::FactView<'_>,
) -> Option<tcl_unit::compilation_unit::CompilationUnit> {
    let (_image, config) =
        tcl_binding::command_binding::body_report::current_analysis(source, analysis)?;
    let input = analysis.resolved_input.as_ref()?;
    if registry.snapshot().semantic_key()
        != input
            .context_registry()
            .commands()
            .snapshot()
            .semantic_key()
    {
        return None;
    }
    let declared =
        tcl_binding::stubs::document_declared_surface(source, None, input.unit_profile().name);
    let entry = tcl_binding::command_binding::SourceAnalysisEntry::for_supplied_source(
        registry,
        input,
        config,
        Some(input.unit_profile()),
    );
    Some(
        tcl_unit::compilation_unit::CompilationUnit::build_with_analysis_input(
            source,
            tcl_unit::compilation_unit::UnitBuildOptions {
                registry,
                defer_top_level: false,
                config,
                dialect: Some(input.unit_profile()),
                external_call_sites: None,
                declared_commands: Some(&declared),
            },
            Some(&entry),
            input,
        ),
    )
}

/// Known source contents at a retained word; no erasure or execution licence.
#[must_use]
pub fn known_word_contents(
    unit: &tcl_unit::compilation_unit::CompilationUnit,
    registry: tcl_registry::facts::FactView<'_>,
    span: tcl_lexer::Span,
) -> Option<String> {
    unit.functions().find_map(|function| {
        let metadata =
            function.invocation_metadata_context_for_module(registry, &unit.ir_module)?;
        if metadata.permits_logical_source_names() {
            let values = tcl_unit::value_queries::OriginalDiagnosticValues::for_module_function(
                &unit.ir_module,
                function,
                registry,
            )?;
            let (statement, word) = values.word_at(span)?;
            return values.word_contents(statement, word);
        }
        let config = function.source_metadata_input()?.lexer_config();
        let (statement, word) = function.word_at(span)?;
        let (value, _) =
            tcl_unit::value_queries::proven_word_value(function, statement, word, config)?;
        value.as_str().ok().map(str::to_owned)
    })
}
