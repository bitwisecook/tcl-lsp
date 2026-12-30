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

//! Retained diagnostic subjects and current source-only authoring advice.

use std::collections::BTreeMap;
use tcl_registry::facts::FactView;

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_diagnostics::compiler_checks::Diagnostic;
use tcl_ide_model::source_structure::SourceStructure;
use tcl_lexer::{ExecutablePart, NativeWord, SourceImage, Span};

/// One current selected source command. These are authoring/metadata facts,
/// not a live command, compiler preparation, Normal or runtime effect grant.
pub(super) struct SourceCommand {
    pub canonical: String,
    pub words: Vec<NativeWord>,
    pub span: Span,
}

/// Exact supported ASCII source literal, for authored Registry vocabulary.
/// Escaped/computed/expanded units remain unavailable rather than becoming a
/// native name or borrowing a reporting spelling.
pub(super) fn source_literal(word: &NativeWord) -> Option<&str> {
    if word.group().expand {
        return None;
    }
    let bytes = word
        .image()
        .bytes()
        .get(word.content_span().ok()?.as_range())?;
    if !bytes.is_ascii()
        || bytes
            .iter()
            .any(|byte| matches!(byte, b'\\' | b'$' | b'[' | b']'))
    {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}

pub(super) fn current_commands(
    source: &str,
    analysis: &AnalysisResult,
    registry: FactView<'_>,
) -> Option<Vec<SourceCommand>> {
    use tcl_binding::registry_invocation::InvocationWordOrigin;
    let image = SourceImage::document(source);
    let config = analysis.body_lexer_config?;
    let current_registry = analysis.resolved_registry()?;
    if !analysis.matches_original_source_image(&image, config)
        || current_registry.snapshot().semantic_key() != registry.snapshot().semantic_key()
    {
        return None;
    }
    let mut commands = BTreeMap::new();
    let context = analysis.resolved_input.as_ref()?.context_registry();
    let structure = SourceStructure::capture(source, Some(analysis), config)?;
    for segment in structure.into_commands() {
        let Some(selected) =
            tcl_binding::registry_invocation::source_structure::source_registry_words(
                source, analysis, &segment,
            )
        else {
            continue;
        };
        // Hardening a separately issued sink/read needs its actual source
        // command and whole words, not complete roles for every operand.
        // Shared barriers, arity and written-origin checks remain intact.
        if !selected.matches_source(&image, config)
            || !selected.matches_registry(registry)
            || selected.origins().len() != segment.argv.len()
            || selected
                .origins()
                .iter()
                .enumerate()
                .any(|(index, origin)| !match origin {
                    InvocationWordOrigin::Written(written) => *written == index,
                    // A Native lookup proves the written head's registry command.
                    InvocationWordOrigin::ResolvedHead => index == 0,
                    _ => false,
                })
            || selected.with_source_schema(&context, |schema| {
                schema
                    .argument_count_for_arity()
                    .is_none_or(|count| schema.semantics.arity.accepts(count))
            }) != Some(true)
        {
            continue;
        }
        let Some(head) = selected.head_source().and_then(|operand| operand.word()) else {
            continue;
        };
        let Some(arguments) = selected
            .operands()
            .iter()
            .map(|operand| operand.as_ref()?.word().cloned())
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        let mut words = Vec::with_capacity(arguments.len() + 1);
        words.push(head.clone());
        words.extend(arguments);
        if words
            .iter()
            .any(|word| word.group().expand || word.image() != &image || word.config() != config)
        {
            continue;
        }
        let span = Span::new(head.span().start(), words.last()?.span().end());
        commands.insert(
            span.start(),
            SourceCommand {
                canonical: selected.command().to_owned(),
                words,
                span,
            },
        );
    }
    Some(commands.into_values().collect())
}

/// A Native issuer carries no separate source context; its currency was
/// already checked against `analysis`, whose input then owns the sink words.
pub(super) fn selected_sink<'a>(
    commands: &'a [SourceCommand],
    analysis: &AnalysisResult,
    diagnostic: &Diagnostic,
) -> Option<&'a SourceCommand> {
    let sink = diagnostic.taint_subject()?.source_sink()?;
    let input = match diagnostic.evidence.source_context.as_ref() {
        Some(context) => context.analysis_input(),
        None => analysis.resolved_input.as_ref()?,
    };
    let mut candidates = commands.iter().filter(|command| {
        sink.matches_original_words(&command.words, input)
            && (contains(command.span, diagnostic.span) || contains(diagnostic.span, command.span))
    });
    let first = candidates.next()?;
    candidates.next().is_none().then_some(first)
}

fn contains(outer: Span, inner: Span) -> bool {
    outer.start() <= inner.start() && inner.end() <= outer.end()
}

/// One actual source read in the issuer's sink-use extent. Native reads must
/// independently belong to the current analysis; the producer's variable
/// label is never converted into a native key.
pub(super) fn selected_read(
    source: &str,
    analysis: &AnalysisResult,
    command: &SourceCommand,
    diagnostic: &Diagnostic,
) -> Option<Span> {
    let subject = diagnostic.taint_subject()?;
    let image = SourceImage::document(source);
    let config = analysis.body_lexer_config?;
    let mut candidates = Vec::new();
    for word in command.words.iter().skip(1) {
        let arena = word.executable_parts();
        for part in arena.all_parts() {
            let ExecutablePart::Variable { name, index } = &part.part else {
                continue;
            };
            if index.is_some()
                || part.span.start() < diagnostic.span.start()
                // A diagnostic's span leaves out a closing brace.
                || name.end() > diagnostic.span.end()
            {
                continue;
            }
            if analysis.has_original_vendor_source_names()
                || analysis.allows_retained_logical_declaration_advice()
            {
                // Selected source syntax, rather than a physical/native name recipe.
                if image.bytes().get(name.as_range())? != subject.variable().as_bytes() {
                    continue;
                }
            } else {
                // The written name only narrows the issuer's extent to the
                // subject's own read; the native root still owns its identity.
                if image.bytes().get(name.as_range())? != subject.variable().as_bytes() {
                    continue;
                }
                let root =
                    analysis.original_variable_root_in_source(&image, config, part.span.start())?;
                if root.part_span() != part.span {
                    return None;
                }
            }
            if !candidates.contains(&part.span) {
                candidates.push(part.span);
            }
        }
    }
    (candidates.len() == 1).then(|| candidates[0])
}

pub(super) fn helper_publication_proposal(
    source: &str,
    analysis: &AnalysisResult,
    template: &str,
    call: &str,
) -> Option<tcl_binding::command_binding::OriginalSourcePublicationProposal> {
    tcl_unit::source_graph::original_logical_publication_proposal(source, analysis, template, call)
}
