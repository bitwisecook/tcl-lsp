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

//! Registry-driven traversal of potential Tcl source regions.
//!
//! Consumers that need to inspect a command embedded in another command must
//! not each invent a partial list of body-bearing commands.  This walker keeps
//! the source-coordinate and command-identity rules in one place: it visits
//! normal body arguments, clause-list arm bodies, lambda bodies, definition
//! members, and live command substitutions.

use crate::original_invocation::schema_script_arguments;
use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::lambda_literal::{split_lambda_literal, split_original_lambda_literal};
use tcl_compiler::realm::CommandBindingRealm;
use tcl_dialect::model::SurfaceQuery;
use tcl_lexer::{Lexer, LexerConfig, SourceMap, Token, TokenType, close_quote_offset_in};
use tcl_registry::definer::DefinitionBodyGrammar;
use tcl_registry::{ArgRole, CommandRegistry, ScriptTiming};
use tcl_source::segment::SegmentedCommand;
use tcl_source::segment::segment_commands_with_offset_and_config;

use crate::oo_body::{HeadWords, is_member, member_body_indices_in, next_definition_grammar};

/// Defensive recursion limit shared by executable-source walkers.
const MAX_EXECUTABLE_REGION_DEPTH: tcl_core_types::RecursionLimit =
    tcl_core_types::RecursionLimit(256);

/// Whether source belongs to the direct region or a potential body.
/// This classification supplies no reached execution, frame, effects or completion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExecutableContext {
    /// Top-level source or a live command-substitution source region.
    Direct,
    /// A registry-declared body, case action, definition body, or lambda body.
    PotentialBody,
}

/// The deepest potential source region containing a cursor.
///
/// `start` follows the delimiter that introduced the region. `depth` is the
/// lexer nesting depth required to interpret its prefix with the same grammar
/// as [`visit_executable_commands`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ExecutableRegion {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) depth: u32,
}

struct RegionProbe {
    cursor: usize,
    best: Option<ExecutableRegion>,
}

impl RegionProbe {
    fn consider(&mut self, start: usize, end: usize, depth: u32) {
        if start <= self.cursor
            && self.cursor <= end
            && self.best.is_none_or(|best| depth > best.depth)
        {
            self.best = Some(ExecutableRegion { start, end, depth });
        }
    }
}

/// Visit original potential source regions under the same retained analysis.
/// Body applicability stays conditional; this supplies no execution or frame.
/// Returning `true` stops the complete traversal at the current command;
/// collectors return `false` to continue through later roots and child regions.
pub(crate) fn visit_analysis_executable_commands(
    source: &str,
    analysis: &AnalysisResult,
    visitor: &mut impl FnMut(&SegmentedCommand, HeadWords<'_>, ExecutableContext) -> bool,
) {
    let Some((config, registry, identities)) = analysis_walk_inputs(source, analysis) else {
        return;
    };
    let input = analysis
        .resolved_input
        .as_ref()
        .expect("validated original input");
    let mut walk = ExecutableWalker {
        source,
        config,
        registry,
        availability: Some(input.availability_context().authoring_query()),
        identities,
        visitor,
        region_probe: None,
        coverage_regions: None,
        analysis: Some(analysis),
        definition_parent: None,
    };
    let _ = walk.region(0, source.len(), 0, None, ExecutableContext::Direct);
}

/// Outcome of a checked potential-source traversal. A complete inventory
/// covers original source syntax only, never execution, frames or completion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PotentialSourceVisit {
    /// Every independently checked region and command was visited.
    Complete,
    /// Positive observations survive an unrepresented or unchecked phase.
    Incomplete,
    /// The consumer stopped before a complete inventory was produced.
    Stopped,
    /// The actual source/input/configuration correspondence is unavailable.
    Unavailable,
}

/// Visit the existing potential-source owner while retaining independent
/// shared syntax coverage. Missing roles, bodies, parse/depth phases or source
/// regions cannot turn a partial positive traversal into a complete negative.
/// Reference-only syntax cannot donate a potential-evaluation region: if the
/// shared syntax inventory contains one this traversal excludes, coverage is
/// conservatively incomplete even when its body is empty.
#[must_use]
pub(crate) fn visit_checked_analysis_executable_commands(
    source: &str,
    analysis: &AnalysisResult,
    visitor: &mut impl FnMut(&SegmentedCommand, HeadWords<'_>, ExecutableContext) -> bool,
) -> PotentialSourceVisit {
    visit_checked_analysis_executable_commands_with_regions(
        source,
        analysis,
        visitor,
        &mut Vec::new(),
    )
}

/// The same checked traversal, retaining its actual visited source regions only
/// after independent phase/command/child coverage is complete. Partial visits
/// cannot publish a complete child-region inventory.
#[must_use]
pub(crate) fn visit_checked_analysis_executable_commands_with_regions(
    source: &str,
    analysis: &AnalysisResult,
    visitor: &mut impl FnMut(&SegmentedCommand, HeadWords<'_>, ExecutableContext) -> bool,
    completed_regions: &mut Vec<(tcl_lexer::Span, u32)>,
) -> PotentialSourceVisit {
    checked_visit(source, analysis, visitor, completed_regions, |coverage| {
        coverage.applicability(source, analysis)
            == Some(crate::SourceSyntaxCoverageApplicability::Complete)
    })
}

/// The checked traversal, where commands without a registry schema count as
/// covered only once `proved` accepts them after the visit.
#[must_use]
pub(crate) fn visit_checked_analysis_executable_commands_proving(
    source: &str,
    analysis: &AnalysisResult,
    visitor: &mut impl FnMut(&SegmentedCommand, HeadWords<'_>, ExecutableContext) -> bool,
    proved: impl Fn(tcl_lexer::Span) -> bool,
) -> PotentialSourceVisit {
    checked_visit(source, analysis, visitor, &mut Vec::new(), |coverage| {
        coverage.complete_with_proved_commands(source, analysis, proved)
    })
}

fn checked_visit(
    source: &str,
    analysis: &AnalysisResult,
    visitor: &mut impl FnMut(&SegmentedCommand, HeadWords<'_>, ExecutableContext) -> bool,
    completed_regions: &mut Vec<(tcl_lexer::Span, u32)>,
    applicable: impl FnOnce(&crate::SourceSyntaxCoverage) -> bool,
) -> PotentialSourceVisit {
    completed_regions.clear();
    let Some((config, registry, identities)) = analysis_walk_inputs(source, analysis) else {
        return PotentialSourceVisit::Unavailable;
    };
    let Some(coverage) = crate::SourceSyntaxCoverage::capture(source, analysis) else {
        return PotentialSourceVisit::Unavailable;
    };
    let Some(expected) = coverage.commands(source, analysis) else {
        return PotentialSourceVisit::Unavailable;
    };
    let mut expected_at = std::collections::BTreeMap::<_, Vec<usize>>::new();
    for (index, command) in expected.iter().enumerate() {
        expected_at
            .entry((command.span.start(), command.span.end()))
            .or_default()
            .push(index);
    }
    let mut observed = vec![false; expected.len()];
    let mut regions = Vec::new();
    let mut checked_visitor =
        |command: &SegmentedCommand, head: HeadWords<'_>, context: ExecutableContext| {
            if let Some(indices) = expected_at.get(&(command.span.start(), command.span.end())) {
                for &index in indices {
                    if expected[index].all_tokens == command.all_tokens {
                        observed[index] = true;
                    }
                }
            }
            visitor(command, head, context)
        };
    let input = analysis
        .resolved_input
        .as_ref()
        .expect("validated original input");
    let mut walk = ExecutableWalker {
        source,
        config,
        registry,
        availability: Some(input.availability_context().authoring_query()),
        identities,
        visitor: &mut checked_visitor,
        region_probe: None,
        coverage_regions: Some(&mut regions),
        analysis: Some(analysis),
        definition_parent: None,
    };
    if walk.region(0, source.len(), 0, None, ExecutableContext::Direct) {
        return PotentialSourceVisit::Stopped;
    }
    let region_keys = regions
        .iter()
        .copied()
        .map(|(span, depth)| (span.start(), span.end(), depth))
        .collect::<std::collections::BTreeSet<_>>();
    let all_regions = coverage
        .script_regions(source, analysis)
        .is_some_and(|expected| {
            expected
                .iter()
                .all(|(span, depth)| region_keys.contains(&(span.start(), span.end(), *depth)))
        });
    if all_regions && applicable(&coverage) && observed.iter().all(|seen| *seen) {
        completed_regions.extend(regions);
        PotentialSourceVisit::Complete
    } else {
        PotentialSourceVisit::Incomplete
    }
}

/// Innermost original source region under the actual complete input/Registry.
pub(crate) fn innermost_analysis_executable_region_at(
    source: &str,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    cursor: usize,
) -> Option<ExecutableRegion> {
    let (config, actual_registry, identities) = analysis_walk_inputs(source, analysis)?;
    if cursor > source.len()
        || registry.snapshot().semantic_key() != actual_registry.snapshot().semantic_key()
    {
        return None;
    }
    let input = analysis.resolved_input.as_ref()?;
    let mut probe = RegionProbe { cursor, best: None };
    let mut visitor =
        |_command: &SegmentedCommand, _head: HeadWords<'_>, _context: ExecutableContext| false;
    let mut walk = ExecutableWalker {
        source,
        config,
        registry: actual_registry,
        availability: Some(input.availability_context().authoring_query()),
        identities,
        visitor: &mut visitor,
        region_probe: Some(&mut probe),
        coverage_regions: None,
        analysis: Some(analysis),
        definition_parent: None,
    };
    let _ = walk.region(0, source.len(), 0, None, ExecutableContext::Direct);
    if let Some(region) = identities.original_incomplete_body_region_at(
        &tcl_lexer::SourceImage::document(source),
        config,
        u32::try_from(cursor).ok()?,
        actual_registry,
    ) {
        probe.consider(region.start() as usize, region.end() as usize, 1);
    }
    probe.best
}

fn analysis_walk_inputs<'a>(
    source: &str,
    analysis: &'a AnalysisResult,
) -> Option<(LexerConfig, &'a CommandRegistry, &'a CommandBindingRealm)> {
    let config = analysis.body_lexer_config?;
    let input = analysis.resolved_input.as_ref()?;
    let image = tcl_lexer::SourceImage::document(source);
    if input.lexer_config() != config || !analysis.matches_original_source_image(&image, config) {
        return None;
    }
    Some((
        config,
        analysis.resolved_registry()?,
        analysis.retained_command_realm()?,
    ))
}

struct ExecutableWalker<'a, F> {
    source: &'a str,
    config: LexerConfig,
    registry: &'a CommandRegistry,
    availability: Option<SurfaceQuery<'a>>,
    identities: &'a CommandBindingRealm,
    visitor: &'a mut F,
    region_probe: Option<&'a mut RegionProbe>,
    coverage_regions: Option<&'a mut Vec<(tcl_lexer::Span, u32)>>,
    analysis: Option<&'a AnalysisResult>,
    definition_parent: Option<tcl_compiler::registry_invocation::OriginalSourceScriptBody>,
}

impl<F: FnMut(&SegmentedCommand, HeadWords<'_>, ExecutableContext) -> bool>
    ExecutableWalker<'_, F>
{
    fn begin_region(&mut self, start: usize, end: usize, depth: u32) -> bool {
        if MAX_EXECUTABLE_REGION_DEPTH.exceeded(depth) || start > end || end > self.source.len() {
            return false;
        }
        if let Some(probe) = self.region_probe.as_deref_mut() {
            probe.consider(start, end, depth);
        }
        if let Some(regions) = self.coverage_regions.as_deref_mut() {
            let (Ok(start), Ok(end)) = (u32::try_from(start), u32::try_from(end)) else {
                return false;
            };
            regions.push((tcl_lexer::Span::new(start, end), depth));
        }
        start < end
    }

    fn original_region(
        &mut self,
        span: tcl_lexer::Span,
        depth: u32,
        parent: Option<tcl_compiler::registry_invocation::OriginalSourceScriptBody>,
        context: ExecutableContext,
    ) -> bool {
        let previous = std::mem::replace(&mut self.definition_parent, parent);
        let stopped = self.region(
            span.start() as usize,
            span.end() as usize,
            depth,
            None,
            context,
        );
        self.definition_parent = previous;
        stopped
    }

    fn region(
        &mut self,
        start: usize,
        end: usize,
        depth: u32,
        grammar: Option<&'static DefinitionBodyGrammar>,
        context: ExecutableContext,
    ) -> bool {
        if !self.begin_region(start, end, depth) {
            return false;
        }
        let commands = segment_commands_with_offset_and_config(
            &self.source[start..end],
            u32::try_from(start).unwrap_or(0),
            self.config.at_depth(depth),
        );
        let definition_members = self.analysis.and_then(|analysis| {
            let context = analysis.resolved_input.as_ref()?.context_registry();
            self.definition_parent.as_ref()?.definition_member_region(
                &context,
                tcl_lexer::Span::new(u32::try_from(start).ok()?, u32::try_from(end).ok()?),
            )
        });
        for command in &commands {
            let Some(head_tok) = command.argv.first() else {
                continue;
            };
            let head = self
                .identities
                .head_words(command.name(), head_tok.span.start());
            if (self.visitor)(command, head, context) {
                return true;
            }

            // A command substitution is live wherever it appears in a bare
            // or quoted word, including a command's own head.  Braced words
            // are intentionally excluded by `command_substitution_regions`.
            if self.live_substitutions(command, depth, grammar, context) {
                return true;
            }

            if self.analysis.is_some() {
                if self.original_source_regions(command, depth, definition_members.as_ref()) {
                    return true;
                }
                continue;
            }
            let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
            let member = grammar.filter(|g| is_member(g, head.written));
            let body_indices = member.map_or_else(
                || {
                    self.registry
                        .arg_indices_for_role(head.resolved, &args, ArgRole::Body)
                },
                |g| member_body_indices_in(g, head.written, &args, self.availability),
            );
            let next_grammar = next_definition_grammar(head, &args, grammar, self.registry);
            let case_list = self
                .registry
                .case_invocation(head.resolved, &args, self.availability)
                .and_then(|(spec, invocation)| invocation.clause_list_index.map(|i| (spec, i)));

            // A case-list descriptor owns its nested scripts even when the
            // outer list word has no generic `ArgRole::Body`.  In particular,
            // Expect's descriptor supplies its clause bodies directly rather
            // than duplicating that grammar as a flat argument role.
            if let Some((spec, case_index)) = case_list
                && !self.script_is_reference_only(head.resolved, &args, case_index)
                && let (Some(&token), Some(list)) =
                    (command.arg_tokens().get(case_index), args.get(case_index))
                && token.kind == TokenType::Str
                && self.case_list_regions(token, list, &spec, depth, next_grammar)
            {
                return true;
            }

            for index in body_indices {
                if self.script_is_reference_only(head.resolved, &args, index) {
                    continue;
                }
                let Some(&token) = command.arg_tokens().get(index) else {
                    continue;
                };
                if case_list.is_some_and(|(_, case_index)| case_index == index) {
                    continue;
                }
                let single_token = command
                    .arg_single_token()
                    .get(index)
                    .copied()
                    .unwrap_or(false);
                if let Some((body_start, body_end)) =
                    literal_body_region(self.source, token, single_token, self.config)
                    && self.region(
                        body_start,
                        body_end,
                        depth + 1,
                        next_grammar,
                        ExecutableContext::PotentialBody,
                    )
                {
                    return true;
                }
            }

            if self.lambda_regions(command, head.resolved, &args, depth) {
                return true;
            }
        }
        false
    }

    fn lambda_regions(
        &mut self,
        command: &SegmentedCommand,
        resolved: &str,
        args: &[&str],
        depth: u32,
    ) -> bool {
        for index in self
            .registry
            .arg_indices_for_role(resolved, args, ArgRole::LambdaLiteral)
        {
            if self.script_is_reference_only(resolved, args, index) {
                continue;
            }
            let Some(&token) = command.arg_tokens().get(index) else {
                continue;
            };
            let Some(body) = split_lambda_literal(self.source, token)
                .and_then(|elements| elements.braced_body())
            else {
                continue;
            };
            if self.region(
                body.start() as usize,
                body.end() as usize,
                depth + 1,
                None,
                ExecutableContext::PotentialBody,
            ) {
                return true;
            }
        }
        false
    }

    fn original_source_regions(
        &mut self,
        command: &SegmentedCommand,
        depth: u32,
        definition_members: Option<
            &tcl_compiler::registry_invocation::OriginalSourceDefinitionMemberRegion,
        >,
    ) -> bool {
        // naming.core.original-executable-region-context
        // docs/design/analysis/name-resolution-proofs/core-original-executable-region-context.md
        let Some(analysis) = self.analysis else {
            return false;
        };
        let Some(input) = analysis.resolved_input.as_ref() else {
            return false;
        };
        let context = input.context_registry();
        if let Some(members) = definition_members
            && let Some(words) = command
                .argv
                .first()
                .and_then(|head| members.original_command_words_at(head.span.start()))
            && let Some(bodies) = members.script_bodies(words)
        {
            for body in bodies {
                if self.original_region(
                    body.content_span(),
                    depth + 1,
                    body.definition_parent().cloned(),
                    ExecutableContext::PotentialBody,
                ) {
                    return true;
                }
            }
            return false;
        }
        if let Some(words) =
            tcl_compiler::registry_invocation::source_structure::source_registry_words(
                self.source,
                analysis,
                command,
            )
        {
            for body in words.source_script_bodies_for(
                &context,
                tcl_compiler::registry_invocation::OriginalSourceScriptPurpose::PotentialEvaluation,
            ) {
                let parent = body.definition_parent_for(&context, self.definition_parent.as_ref());
                if self.original_region(
                    body.content_span(),
                    depth + 1,
                    parent,
                    ExecutableContext::PotentialBody,
                ) {
                    return true;
                }
            }
            if let Some(bodies) = words.source_expression_script_bodies(input) {
                for body in bodies {
                    if self.original_region(
                        body.content_span(),
                        depth + 1,
                        self.definition_parent.clone(),
                        ExecutableContext::PotentialBody,
                    ) {
                        return true;
                    }
                }
            }
            return self.original_lambda_regions(&words, &context, depth);
        }
        if let Some(declared) =
            tcl_compiler::registry_invocation::source_structure::source_declared_command_words(
                self.source,
                analysis,
                command,
            )
        {
            for body in declared.source_script_bodies_for(
                tcl_compiler::registry_invocation::OriginalSourceScriptPurpose::PotentialEvaluation,
            ) {
                if self.original_region(
                    body.content_span(),
                    depth + 1,
                    None,
                    ExecutableContext::PotentialBody,
                ) {
                    return true;
                }
            }
        }
        false
    }

    fn original_lambda_regions(
        &mut self,
        words: &tcl_compiler::registry_invocation::source_structure::OriginalRegistryWords,
        context: &tcl_registry::model::ContextRegistry,
        depth: u32,
    ) -> bool {
        let executable = words
            .with_source_schema(context, schema_script_arguments)
            .flatten()
            .unwrap_or_default();
        for (index, role) in words.roles().unwrap_or_default() {
            if *role != ArgRole::LambdaLiteral || !executable.contains(index) {
                continue;
            }
            let Some(word) = words
                .operands()
                .get(*index)
                .and_then(Option::as_ref)
                .and_then(|operand| operand.word())
            else {
                continue;
            };
            let Some(body) =
                split_original_lambda_literal(word).and_then(|fields| fields.braced_body())
            else {
                continue;
            };
            if self.original_region(body, depth + 1, None, ExecutableContext::PotentialBody) {
                return true;
            }
        }
        false
    }

    fn live_substitutions(
        &mut self,
        command: &SegmentedCommand,
        depth: u32,
        grammar: Option<&'static DefinitionBodyGrammar>,
        context: ExecutableContext,
    ) -> bool {
        if self.analysis.is_some() {
            let image = tcl_lexer::SourceImage::document(self.source);
            let Ok(plan) = tcl_lexer::native_script_words_in(image, command.span, self.config)
            else {
                return false;
            };
            for command in plan.commands {
                for word in command.words {
                    for part in word.executable_parts().all_parts() {
                        if let tcl_lexer::ExecutablePart::Command { body } = part.part
                            && self.original_region(
                                body,
                                depth + 1,
                                self.definition_parent.clone(),
                                context,
                            )
                        {
                            return true;
                        }
                    }
                }
            }
            return false;
        }
        command.argv.iter().any(|token| {
            command_substitution_regions(self.source, self.config, *token)
                .into_iter()
                .any(|(start, end)| self.region(start, end, depth + 1, grammar, context))
        })
    }

    fn script_is_reference_only(&self, head: &str, args: &[&str], index: usize) -> bool {
        self.registry
            .script_timing(head, args, index, self.availability)
            == Some(ScriptTiming::ReferenceOnly)
    }

    fn case_list_regions(
        &mut self,
        token: Token,
        list: &str,
        spec: &tcl_registry::CaseListSpec,
        depth: u32,
        grammar: Option<&'static DefinitionBodyGrammar>,
    ) -> bool {
        // The compiler-owned flattener is the source-coordinate bridge between
        // a Tcl list element and a source token.  Besides braced actions, it
        // marks a substitution-free quoted action as `Str`; dynamic and
        // backslash-built actions remain opaque, so this traversal cannot
        // invent a statically executable body.
        for (_, (body_text, body_token)) in tcl_source::segment::flatten_case_list_clauses(
            self.source,
            list,
            token,
            &spec.shape(),
            self.config,
        ) {
            if spec.fallthrough_body == Some(body_text.as_str()) {
                continue;
            }
            let Some((start, end)) = case_action_region(self.source, body_token) else {
                continue;
            };
            if self.region(
                start,
                end,
                depth + 1,
                grammar,
                ExecutableContext::PotentialBody,
            ) {
                return true;
            }
        }
        false
    }
}

/// Return a statically executable case action's verbatim script region.
///
/// [`tcl_source::segment::flatten_case_list_clauses`] only gives a
/// `TokenType::Str` body token to an action that it proved literal.  List
/// elements may still be braced, quoted, or bare, so strip their opening
/// delimiter here while retaining the segmenter's absolute spans.  The list
/// parser's token end is already the byte at the closing delimiter.
fn case_action_region(source: &str, token: Token) -> Option<(usize, usize)> {
    if token.kind != TokenType::Str {
        return None;
    }
    let start = token.span.start() as usize;
    let end = token.span.end() as usize;
    if start >= end || end > source.len() {
        return None;
    }
    let bytes = source.as_bytes();
    let start = start + usize::from(matches!(bytes.get(start), Some(b'{' | b'"')));
    // Empty actions are still executable regions: the cursor between their
    // delimiters must leave the containing `switch`/`expect` signature before
    // the user types the action's first command.
    (start <= end).then_some((start, end))
}

/// Return a registry-declared body's statically source-mappable script region.
///
/// Braced words are literal by Tcl definition. A substitution-free quoted
/// word is literal as well, provided it contains no backslash sequence whose
/// decoded value would differ from the written source. Compound quoted words
/// (`"puts $value"`, `"[build]"`) have multiple lexer fragments and are
/// deliberately withheld: reparsing their written source would invent a body
/// that does not exist until the enclosing command performs substitution.
fn literal_body_region(
    source: &str,
    token: Token,
    single_token: bool,
    config: LexerConfig,
) -> Option<(usize, usize)> {
    match token.kind {
        TokenType::Str => braced_body_region(source, token),
        TokenType::Esc if single_token => quoted_literal_body_region(source, token, config),
        _ => None,
    }
}

/// Return a braced body's verbatim source content, excluding delimiters.
fn braced_body_region(source: &str, token: Token) -> Option<(usize, usize)> {
    let start = token.span.start() as usize + token.content_offset as usize;
    let raw_end = token.span.end() as usize;
    let bytes = source.as_bytes();
    let end = if raw_end > start && raw_end - start == 1 && bytes.get(raw_end - 1) == Some(&b'}') {
        start
    } else {
        raw_end
    };
    // Keep `{}` as a zero-length region. `begin_region` probes it before
    // declining to segment commands, so signature help cannot fall back to
    // the containing command while the caret awaits the body's first command.
    (start <= end && end <= source.len()).then_some((start, end))
}

/// Return a substitution-free quoted body's verbatim content.
fn quoted_literal_body_region(
    source: &str,
    token: Token,
    config: LexerConfig,
) -> Option<(usize, usize)> {
    if token.kind != TokenType::Esc || token.content_offset != 1 {
        return None;
    }
    let raw_start = token.span.start() as usize;
    let raw_end = token.span.end() as usize;
    let bytes = source.as_bytes();
    if raw_start >= source.len() || raw_end > source.len() || bytes[raw_start] != b'"' {
        return None;
    }

    let start = raw_start + 1;
    // The shared quote scanner owns close semantics (including escaped quotes
    // and nested command substitutions). An unterminated opening token runs
    // through EOF, which is also the provisional inner end signature help
    // needs while the closing quote is still being typed.
    let end = close_quote_offset_in(source, raw_start, config)
        .map_or_else(|| (raw_end == source.len()).then_some(raw_end), Some)?;
    let content = source.get(start..end)?;
    (!content.as_bytes().contains(&b'\\')).then_some((start, end))
}

/// Locate active bracket substitutions inside one token, preserving absolute
/// offsets.  The segmenter coalesces compound bare/quoted words into `Esc`,
/// so those are re-lexed to recover every embedded `Cmd` fragment.
pub(crate) fn command_substitution_regions(
    source: &str,
    config: LexerConfig,
    token: Token,
) -> Vec<(usize, usize)> {
    let start = token.span.start() as usize;
    let end = token.span.end() as usize;
    if start >= end || end > source.len() {
        return Vec::new();
    }
    let strip = |fragment_start: usize, fragment_end: usize| {
        let inner_start =
            fragment_start + usize::from(source.as_bytes().get(fragment_start) == Some(&b'['));
        let inner_end = fragment_end
            - usize::from(
                fragment_end > inner_start
                    && source.as_bytes().get(fragment_end - 1) == Some(&b']'),
            );
        (inner_start, inner_end)
    };
    match token.kind {
        TokenType::Cmd => vec![strip(start, end)],
        TokenType::Esc if source.as_bytes()[start..end].contains(&b'[') => {
            let Ok(tokens) = Lexer::with_source_map(
                SourceMap::new(&source[start..end]),
                tcl_lexer::SourceSegmentationPurpose::NestedScript.config(config),
            )
            .tokenise_all() else {
                return Vec::new();
            };
            tokens
                .into_iter()
                .filter(|token| token.kind == TokenType::Cmd)
                .map(|token| {
                    strip(
                        start + token.span.start() as usize,
                        start + token.span.end() as usize,
                    )
                })
                .collect()
        }
        _ => Vec::new(),
    }
}
