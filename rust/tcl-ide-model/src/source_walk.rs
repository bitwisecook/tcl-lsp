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

//! Checked source traversal shared by original-invocation and editor features.

use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_lexer::LexerConfig;
use tcl_registry::ArgRole;
use tcl_registry::facts::FactView;
use tcl_source::segment::{SegmentedCommand, segment_commands_with_offset_and_config};

/// An original variable component's name data and complete written extent.
/// Array shape supplies no scalar capture or replacement permission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariableReference {
    pub name: String,
    pub span: tcl_lexer::Span,
    pub array: bool,
}

fn component_variable_references(
    source: &str,
    arenas: &[tcl_lexer::ExecutablePartArena],
    config: LexerConfig,
) -> Option<Vec<VariableReference>> {
    let mut references = std::collections::BTreeMap::new();
    for arena in arenas {
        if arena.image().bytes() != source.as_bytes() {
            return None;
        }
        for part in arena.all_parts() {
            match part.part {
                tcl_lexer::ExecutablePart::Variable { .. } => {
                    let text = arena.bytes(part.span)?;
                    let reference = tcl_lexer::word_parts::whole_var_ref(text, config).ok()??;
                    let root =
                        tcl_syntax::naming::variable_reference_root_bytes(text, config).ok()??;
                    let name = std::str::from_utf8(root).ok()?;
                    if name.contains('\0') {
                        return None;
                    }
                    let selected = VariableReference {
                        name: name.to_owned(),
                        span: part.span,
                        array: reference.index.is_some()
                            || tcl_syntax::naming::split_element_ref_bytes(reference.name)
                                .is_some(),
                    };
                    if let Some(previous) =
                        references.insert((part.span.start(), part.span.end()), selected.clone())
                        && previous != selected
                    {
                        return None;
                    }
                }
                tcl_lexer::ExecutablePart::ParseError(_)
                | tcl_lexer::ExecutablePart::Expression { .. } => return None,
                tcl_lexer::ExecutablePart::Command { .. } | tcl_lexer::ExecutablePart::Text(_) => {}
            }
        }
    }
    Some(references.into_values().collect())
}

/// The selected template facet remains distinct from a non-template command;
/// unavailable source/options stay in the independent outer Option.
pub(crate) enum TemplateSubstitution {
    /// The selected command performs no template substitution.
    NotSubstitution,
    /// The selected descriptor owns these template-kind metadata flags.
    Selected(tcl_registry::substitution::SubstitutionKinds),
}

/// Refactoring traversal over the actual retained document configuration and
/// positioned command owner. Conditional structure cannot certify execution.
pub struct FrameWalk<'a> {
    analysis: &'a tcl_diagnostics::analyser::AnalysisResult,
    dialect: &'static tcl_dialect::DialectProfile,
    nesting: FactView<'a>,
    identities: &'a tcl_binding::realm::CommandBindingRealm,
    lexical: bool,
    complete: std::cell::Cell<bool>,
    config: LexerConfig,
}

impl<'a> FrameWalk<'a> {
    /// Complete lexer configuration retained by this frame walk.
    pub const fn config(&self) -> LexerConfig {
        self.config
    }

    /// Authoring profile selected by the retained analysis.
    pub const fn profile(&self) -> &'static tcl_dialect::DialectProfile {
        self.dialect
    }

    /// Analysis that owns this frame walk's original source facts.
    pub const fn analysis(&self) -> &'a tcl_diagnostics::analyser::AnalysisResult {
        self.analysis
    }

    /// Registry facts used to select nested source roles.
    pub const fn registry(&self) -> FactView<'a> {
        self.nesting
    }

    pub fn new(
        source: &str,
        analysis: &'a tcl_diagnostics::analyser::AnalysisResult,
    ) -> Option<Self> {
        let current = crate::original_context::CurrentSourceContext::capture(source, analysis)?;
        let config = current.config();
        let dialect = current.profile();
        Some(Self {
            analysis,
            dialect,
            nesting: current.registry(),
            identities: analysis.retained_command_realm()?,
            lexical: analysis.allows_lexical_declaration_advice(),
            complete: std::cell::Cell::new(true),
            config,
        })
    }

    pub fn complete(&self) -> bool {
        self.complete.get()
    }

    pub fn registry_facts(&self) -> FactView<'a> {
        self.nesting
    }

    pub fn tokens(
        &self,
        source: &str,
        command: &SegmentedCommand,
    ) -> tcl_binding::command_binding::ir::CommandTokens {
        let mut tokens = tcl_binding::command_binding::ir::CommandTokens::from_segmented(
            &tcl_lexer::SourceMap::new(source),
            self.config,
            command,
        );
        self.identities.stamp_original_tokens(&mut tokens);
        tokens
    }

    pub fn structure(
        &self,
        source: &str,
        command: &SegmentedCommand,
    ) -> Option<tcl_binding::registry_invocation::ResolvedStatementInvocation> {
        self.structure_of_tokens(&self.tokens(source, command))
    }

    /// Structure of tokens already stamped for this walk's actual owner.
    pub fn structure_of_tokens(
        &self,
        tokens: &tcl_binding::command_binding::ir::CommandTokens,
    ) -> Option<tcl_binding::registry_invocation::ResolvedStatementInvocation> {
        tcl_binding::registry_invocation::original_structured_invocation_with_metadata_context(
            self.nesting,
            self.metadata_context()?,
            tokens,
        )
    }

    /// Actual quiet-store evidence remains distinct from syntax-only roles.
    pub fn quiet_store_for_rename_coverage(
        &self,
        source: &str,
        command: &SegmentedCommand,
    ) -> Option<tcl_binding::registry_invocation::OriginalQuietScalarStoreSourceCoverage<'a>> {
        tcl_binding::registry_invocation::original_authored_quiet_store_for_source_coverage(
            source,
            self.analysis,
            &self.tokens(source, command),
        )
    }

    /// Deferred declaration geometry under its own original source lookup.
    /// The returned body is surveyed separately; no caller frame is inherited.
    pub fn procedure_declaration_for_rename_coverage(
        &self,
        source: &str,
        command: &SegmentedCommand,
    ) -> Option<(
        tcl_binding::registry_invocation::ResolvedStatementInvocation,
        tcl_lexer::Span,
    )> {
        let selected = tcl_binding::registry_invocation::original_authored_procedure_declaration_for_source_coverage(
            self.nesting, self.metadata_context()?, &self.tokens(source, command),
        )?;
        let words = self.native_words(source, command)?;
        let body = words.get(3)?;
        if body.group().kind != tcl_lexer::WordKind::Braced || body.group().expand {
            return None;
        }
        Some((selected, body.content_span().ok()?))
    }

    /// Exact authored result completion plus every original command argument.
    /// This neither reopens the ordinary structure path nor supplies Normal.
    pub fn result_completion_for_rename_coverage(
        &self,
        source: &str,
        command: &SegmentedCommand,
    ) -> Option<tcl_binding::registry_invocation::OriginalAuthoredResultCompletionSourceCoverage<'a>>
    {
        tcl_binding::registry_invocation::original_authored_result_completion_for_source_coverage(
            source,
            self.analysis,
            &self.tokens(source, command),
        )
    }

    /// Borrow complete metadata from this actual document owner. Missing,
    /// foreign or changed source policy cannot reopen standalone assistance.
    pub fn metadata_context(
        &self,
    ) -> Option<tcl_binding::registry_invocation::InvocationMetadataContext<'a>> {
        tcl_binding::registry_invocation::InvocationMetadataContext::for_source_input(
            self.nesting,
            self.analysis.resolved_input.as_ref()?,
            self.config,
            Some(self.dialect),
        )
    }

    /// Selected conditional source roles and captured values at this actual
    /// command point. No Native dispatch or editing permission follows.
    pub fn source_words(
        &self,
        source: &str,
        command: &SegmentedCommand,
    ) -> Option<tcl_binding::registry_invocation::source_structure::OriginalRegistryWords> {
        tcl_binding::registry_invocation::source_structure::source_registry_words(
            source,
            self.analysis,
            command,
        )
    }

    pub fn source_context(&self) -> std::sync::Arc<tcl_registry::model::ContextRegistry> {
        self.analysis
            .resolved_input
            .as_ref()
            .expect("captured actual input")
            .context_registry()
    }

    pub fn source_traits(
        &self,
        source: &str,
        command: &SegmentedCommand,
    ) -> Option<tcl_registry::Traits> {
        self.source_words(source, command)?.with_source_schema(
            &self.analysis.resolved_input.as_ref()?.context_registry(),
            |schema| schema.semantics.traits,
        )
    }

    /// Unknown selected options withdraw the template query; a command that
    /// performs no template substitution retains that separate answer.
    pub(crate) fn substitution_kinds(
        &self,
        source: &str,
        command: &SegmentedCommand,
    ) -> Option<TemplateSubstitution> {
        self.source_words(source, command)?.with_source_schema(
            &self.analysis.resolved_input.as_ref()?.context_registry(),
            |schema| {
                if schema
                    .semantics
                    .traits
                    .contains(tcl_registry::Traits::PERFORMS_SUBSTITUTION)
                {
                    schema
                        .authored_source_substitution_proposal(schema.words.arguments())
                        .map(TemplateSubstitution::Selected)
                } else {
                    Some(TemplateSubstitution::NotSubstitution)
                }
            },
        )?
    }

    pub fn native_words(
        &self,
        source: &str,
        command: &SegmentedCommand,
    ) -> Option<Vec<tcl_lexer::NativeWord>> {
        tcl_binding::registry_invocation::original_native_compiler_words(
            &tcl_lexer::SourceImage::document(source),
            self.tokens(source, command).words(),
            command.argv.first()?.span.start(),
            self.config,
        )
    }

    /// Complete original command geometry from its unchanged whole words.
    /// Reporting token spans can omit a variable closer; these source extents
    /// supply no command relocation, frame or capture permission.
    pub fn command_span_offsets(
        &self,
        source: &str,
        command: &SegmentedCommand,
    ) -> Option<(u32, u32)> {
        self.analysis
            .matches_original_source_image(&tcl_lexer::SourceImage::document(source), self.config)
            .then_some(())?;
        let words = self.native_words(source, command)?;
        Some((words.first()?.span().start(), words.last()?.span().end()))
    }

    /// Exact word and expression components under the selected conditional
    /// grammar. Braced data is never scanned as a variable or script.
    pub fn components(
        &self,
        source: &str,
        command: &SegmentedCommand,
    ) -> Option<Vec<tcl_lexer::ExecutablePartArena>> {
        let words = self.native_words(source, command)?;
        let selected = self.source_words(source, command)?;
        selected.roles()?;
        let mut arenas = words
            .iter()
            .map(|word| word.executable_parts().clone())
            .collect::<Vec<_>>();
        for (written, role) in selected.written_argument_roles() {
            if role != ArgRole::Expr {
                continue;
            }
            let word = words.get(written.checked_add(1)?)?;
            if word.group().kind != tcl_lexer::WordKind::Braced {
                continue;
            }
            let span = word.content_span().ok()?;
            selected.source_expression_script_bodies_at(
                self.analysis.resolved_input.as_ref()?,
                span.start(),
            )?;
            let expression = word.image().bytes().get(span.as_range())?;
            let (tokens, unknown) = tcl_lexer::tokenise_expr_bytes_checked_with_expression_grammar(
                expression,
                &self.config.grammar_over(self.dialect.grammar),
                self.dialect.expr_grammar_base,
                self.dialect.f5_core_expr_grammar(),
            );
            if unknown {
                return None;
            }
            for term in tcl_lexer::expression_terms(expression, &tokens, self.config)? {
                let relative = match term.kind {
                    tcl_lexer::ExprTermKind::Variable
                    | tcl_lexer::ExprTermKind::IndexedVariable
                    | tcl_lexer::ExprTermKind::Command => term.source,
                    tcl_lexer::ExprTermKind::EscapedString => term.value,
                    tcl_lexer::ExprTermKind::Number
                    | tcl_lexer::ExprTermKind::Boolean
                    | tcl_lexer::ExprTermKind::String => continue,
                };
                let part = tcl_lexer::Span::new(
                    span.start().checked_add(relative.start)?,
                    span.start().checked_add(relative.end)?,
                );
                arenas.push(
                    tcl_lexer::ExecutablePartArena::decompose(
                        word.image().clone(),
                        part,
                        tcl_lexer::word_parts::SubstFlags::default(),
                        self.config,
                    )
                    .ok()?,
                );
            }
        }
        if let TemplateSubstitution::Selected(kinds) = self.substitution_kinds(source, command)? {
            let variables = match selected.dialect()?.family()? {
                tcl_dialect::model::Family::Tcl => {
                    tcl_lexer::word_parts::TemplateVariableSyntax::CTcl
                }
                tcl_dialect::model::Family::Jim => {
                    tcl_lexer::word_parts::TemplateVariableSyntax::Jim084
                }
                _ => return None,
            };
            for word in words
                .iter()
                .skip(1)
                .filter(|word| word.group().kind == tcl_lexer::WordKind::Braced)
            {
                arenas.push(
                    tcl_lexer::ExecutablePartArena::decompose_template(
                        word.image().clone(),
                        word.content_span().ok()?,
                        tcl_lexer::word_parts::SubstFlags {
                            vars: kinds.variables,
                            cmds: kinds.commands,
                            backslashes: kinds.backslashes,
                            ..Default::default()
                        },
                        self.config,
                        variables,
                    )
                    .ok()?,
                );
            }
        }
        Some(arenas)
    }

    /// Every `[…]` body written in `command`'s own words. Syntax alone: an
    /// inner command still being typed leaves the outer one without a selected
    /// structure, and [`Self::same_frame_regions`] then reports no region.
    pub fn command_substitution_regions(
        &self,
        source: &str,
        command: &SegmentedCommand,
    ) -> Vec<(usize, usize)> {
        self.components(source, command)
            .iter()
            .flatten()
            .flat_map(tcl_lexer::ExecutablePartArena::all_parts)
            .filter_map(|part| match part.part {
                tcl_lexer::ExecutablePart::Command { body } => {
                    Some((body.start() as usize, body.end() as usize))
                }
                _ => None,
            })
            .collect()
    }

    /// References only from this actual command's selected original components.
    /// The same-frame walker owns command/body descent separately.
    pub fn variable_references(
        &self,
        source: &str,
        command: &SegmentedCommand,
    ) -> Option<Vec<VariableReference>> {
        component_variable_references(source, &self.components(source, command)?, self.config)
    }

    /// The bodies of a case list written as one word, when all are known.
    fn listed_case_bodies(
        &self,
        source: &str,
        command: &SegmentedCommand,
        expected: usize,
    ) -> Option<Vec<(usize, usize)>> {
        let bodies = self
            .source_words(source, command)?
            .source_script_bodies_for_mutation_coverage(&self.source_context())?;
        (bodies.len() == expected).then(|| {
            bodies
                .into_iter()
                .map(|body| {
                    let span = body.content_span();
                    (span.start() as usize, span.end() as usize)
                })
                .collect()
        })
    }

    fn original_regions(
        &self,
        source: &str,
        command: &SegmentedCommand,
        structural: bool,
    ) -> Option<Vec<(usize, usize)>> {
        let selected = self.structure(source, command)?;
        let tokens = self.tokens(source, command);
        let words = self.native_words(source, command)?;
        let mut regions = Vec::new();
        if !structural {
            for arena in self.components(source, command)? {
                for part in arena.all_parts() {
                    match part.part {
                        tcl_lexer::ExecutablePart::Command { body } => {
                            regions.push((body.start() as usize, body.end() as usize));
                        }
                        tcl_lexer::ExecutablePart::ParseError(_)
                        | tcl_lexer::ExecutablePart::Expression { .. } => return None,
                        _ => {}
                    }
                }
            }
        }
        let body_kind_matches = if structural {
            selected.facts.body_kind == tcl_registry::BodyKind::Structural
        } else {
            selected.facts.body_kind == tcl_registry::BodyKind::Plain
        };
        let body_span = |argument: usize, element: Option<usize>| -> Option<tcl_lexer::Span> {
            let origin = selected.effective.origins.get(argument.checked_add(1)?)?;
            let tcl_binding::registry_invocation::InvocationWordOrigin::Written(written) = origin
            else {
                return None;
            };
            let word = words.get(*written)?;
            if let Some(element) = element {
                let parent = tokens
                    .source_binding()?
                    .original_written_name_input(&tokens, *written)?;
                let children = parent.original_list_elements_with_source_spans()?;
                let (child, span) = children.get(element)?;
                let span = (*span)?;
                let raw = word.image().bytes().get(span.as_range())?;
                (tcl_syntax::backslash::native_source_literal_bytes(
                    raw,
                    word.image().channel(),
                    child.policy().string_protocol(),
                )
                .ok()?
                .as_ref()
                    == child.bytes())
                .then_some(span)
            } else {
                // A bare word with no substitution or escape is evaluated as
                // its own literal text (`if {1} foo`), exactly as a braced body.
                let literal_bare = word.group().kind == tcl_lexer::WordKind::Bare
                    && matches!(word.tokens(), [token] if token.kind == tcl_lexer::TokenType::Esc)
                    && !word.bytes().contains(&b'\\');
                ((word.group().kind == tcl_lexer::WordKind::Braced || literal_bare)
                    && !word.group().expand)
                    .then_some(())?;
                word.content_span().ok()
            }
        };
        if body_kind_matches {
            use tcl_binding::registry_invocation::AuthoredSourceCaseBodySelection;
            match selected.authored_case_body_selection.as_ref()? {
                AuthoredSourceCaseBodySelection::Selected(cases) => {
                    (!cases.selection_unknown).then_some(())?;
                    if cases.bodies.iter().any(|body| body.list_element.is_some()) {
                        regions.extend(self.listed_case_bodies(
                            source,
                            command,
                            cases.bodies.len(),
                        )?);
                    } else {
                        for body in &cases.bodies {
                            let span = body_span(body.argument, None)?;
                            regions.push((span.start() as usize, span.end() as usize));
                        }
                    }
                }
                AuthoredSourceCaseBodySelection::Unavailable => return None,
                AuthoredSourceCaseBodySelection::NotCase => {
                    for &(index, role) in &selected.facts.arg_roles {
                        if role != ArgRole::Body {
                            continue;
                        }
                        let span =
                            body_span(selected.facts.argument_offset + usize::from(index), None)?;
                        regions.push((span.start() as usize, span.end() as usize));
                    }
                }
            }
        }
        if structural {
            for &(index, role) in &selected.facts.arg_roles {
                if role != ArgRole::LambdaLiteral {
                    continue;
                }
                let span = body_span(selected.facts.argument_offset + usize::from(index), Some(1))?;
                regions.push((span.start() as usize, span.end() as usize));
            }
        }
        regions.sort_unstable();
        regions.dedup();
        Some(regions)
    }

    /// Every command nested inside `command` that still runs in `command`'s
    /// own variable frame, appended to `out` innermost-first.
    ///
    /// The nesting is [`crate::dispatch_regions::nested_dispatch_regions`]'s answer
    /// — the same walker Find All References and the caller-frame scan use for
    /// "which nested scripts run in this frame": an [`ArgRole::Body`] argument
    /// with a `Plain` body kind (`if`, `while`, `foreach`, `try`, `catch`, …),
    /// a `switch`-style clause list flattened through the registry's own
    /// `CaseListSpec`, and every `[…]` command substitution.  A `Structural`
    /// body — `proc`, `namespace eval`, `uplevel`, `oo::define` — and `apply`'s
    /// lambda are deliberately *not* descended: what they read and write are
    /// their own frame's variables, so counting them would put a stranger's
    /// name in a generated parameter list or an `upvar` against a variable the
    /// moved code never touches.
    pub fn nested_same_frame_commands(
        &self,
        source: &str,
        command: &SegmentedCommand,
        out: &mut Vec<SegmentedCommand>,
    ) {
        self.walk_same_frame(source, command, 0, out);
    }

    /// The first command under `command` that reaches the call stack from a
    /// frame the command itself opens, as `apply {{} {info level}}` does.
    ///
    /// Such a frame moves with the code, but its depth and its callers do not
    /// stay the same.  A procedure definition's body runs under some later
    /// call, so it is not entered.  A command with no known grammar is passed
    /// over: this names only what is known to observe the stack.
    pub fn frame_reach_in_opened_frame(
        &self,
        source: &str,
        command: &SegmentedCommand,
    ) -> Option<SegmentedCommand> {
        self.opened_frame_reach(source, command, 0)
    }

    fn opened_frame_reach(
        &self,
        source: &str,
        command: &SegmentedCommand,
        depth: u32,
    ) -> Option<SegmentedCommand> {
        if crate::dispatch_regions::MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) {
            self.complete.set(false);
            return None;
        }
        let traits = self.source_traits(source, command)?;
        if traits.contains(tcl_registry::Traits::DEFINES_PROCEDURE) {
            return None;
        }
        for (start, end) in self.frame_shifted_regions(source, command) {
            let Some(text) = source.get(start..end) else {
                continue;
            };
            for inner in self.segment_nested(text, u32::try_from(start).unwrap_or(0)) {
                let mut running = Vec::new();
                self.nested_same_frame_commands(source, &inner, &mut running);
                running.push(inner);
                for candidate in running {
                    if self
                        .source_traits(source, &candidate)
                        .is_some_and(|traits| traits.intersects(tcl_registry::FRAME_REACH_TRAITS))
                    {
                        return Some(candidate);
                    }
                    if let Some(found) = self.opened_frame_reach(source, &candidate, depth + 1) {
                        return Some(found);
                    }
                }
            }
        }
        None
    }

    fn walk_same_frame(
        &self,
        source: &str,
        command: &SegmentedCommand,
        depth: u32,
        out: &mut Vec<SegmentedCommand>,
    ) {
        if crate::dispatch_regions::MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) {
            self.complete.set(false);
            return;
        }
        for (start, end) in self.same_frame_regions(source, command) {
            let Some(text) = source.get(start..end) else {
                continue;
            };
            for nested in segment_commands_with_offset_and_config(
                text,
                u32::try_from(start).unwrap_or(0),
                self.config.nested(),
            ) {
                if nested.name().is_empty() {
                    continue;
                }
                self.walk_same_frame(source, &nested, depth + 1, out);
                out.push(nested);
            }
        }
    }

    /// Segment the actual complete document under its retained file policy.
    /// Only the initial document traversal calls this method. Currency checks
    /// validate the supplied source; they never select a parsing purpose.
    pub fn segment_document(&self, source: &str) -> Vec<SegmentedCommand> {
        if !self
            .analysis
            .matches_original_source_image(&tcl_lexer::SourceImage::document(source), self.config)
        {
            self.complete.set(false);
            return Vec::new();
        }
        segment_commands_with_offset_and_config(source, 0, self.config)
    }

    /// Segment an extracted body, substitution or selection at its real offset.
    /// Even an equal copy or a region at offset zero has nested parsing purpose.
    /// Parent tokens, input and current source receipts retain their full policy.
    pub fn segment_nested(&self, text: &str, offset: u32) -> Vec<SegmentedCommand> {
        segment_commands_with_offset_and_config(text, offset, self.config.nested())
    }

    /// The regions of `command` that run in `command`'s own variable frame.
    ///
    /// Genuine selected source bodies and original word/expression/template
    /// components own these regions under the complete current input. Unknown
    /// schema, grammar or template switches mark the traversal incomplete.
    pub fn same_frame_regions(
        &self,
        source: &str,
        command: &SegmentedCommand,
    ) -> Vec<(usize, usize)> {
        if !self.lexical {
            return self
                .original_regions(source, command, false)
                .unwrap_or_else(|| {
                    self.complete.set(false);
                    Vec::new()
                });
        }
        self.source_regions(source, command, false)
            .unwrap_or_else(|| {
                self.complete.set(false);
                Vec::new()
            })
    }

    fn source_regions(
        &self,
        source: &str,
        command: &SegmentedCommand,
        structural: bool,
    ) -> Option<Vec<(usize, usize)>> {
        let words = self.source_words(source, command)?;
        words.roles()?;
        let context = self.analysis.resolved_input.as_ref()?.context_registry();
        let kind = words.with_source_schema(&context, |schema| schema.semantics.body_kind)?;
        let mut regions = Vec::new();
        if !structural {
            for arena in self.components(source, command)? {
                for part in arena.all_parts() {
                    match part.part {
                        tcl_lexer::ExecutablePart::Command { body } => {
                            regions.push((body.start() as usize, body.end() as usize));
                        }
                        tcl_lexer::ExecutablePart::ParseError(_)
                        | tcl_lexer::ExecutablePart::Expression { .. } => return None,
                        _ => {}
                    }
                }
            }
        }
        if kind
            == if structural {
                tcl_registry::BodyKind::Structural
            } else {
                tcl_registry::BodyKind::Plain
            }
        {
            let bodies = words.source_script_bodies_for_mutation_coverage(&context)?;
            if !structural
                && bodies
                    .iter()
                    .any(|body| !body.inherits_immediate_caller_source_context(&context))
            {
                return None;
            }
            regions.extend(bodies.into_iter().map(|body| {
                let span = body.content_span();
                (span.start() as usize, span.end() as usize)
            }));
        }
        if structural {
            regions.extend(crate::dispatch_regions::frame_shifted_dispatch_regions(
                source,
                self.analysis,
                self.dialect,
                command,
            ));
        }
        regions.sort_unstable();
        regions.dedup();
        Some(regions)
    }

    /// The regions of `command` that open a variable frame of their own — the
    /// exact complement of [`Self::same_frame_regions`].
    pub fn frame_shifted_regions(
        &self,
        source: &str,
        command: &SegmentedCommand,
    ) -> Vec<(usize, usize)> {
        if !self.lexical {
            return self
                .original_regions(source, command, true)
                .unwrap_or_else(|| {
                    self.complete.set(false);
                    Vec::new()
                });
        }
        self.source_regions(source, command, true)
            .unwrap_or_else(|| {
                self.complete.set(false);
                Vec::new()
            })
    }
}
