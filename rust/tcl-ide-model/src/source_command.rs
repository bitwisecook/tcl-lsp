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

//! Command and body geometry for standalone and analysed editor source.

use tcl_compiler::analyser::AnalysisResult;
use tcl_lexer::{LexerConfig, LineIndex};
use tcl_registry::{ArgRole, facts::FactView};
use tcl_source::segment::{SegmentedCommand, segment_commands_with_offset_and_config};

use crate::original_invocation::schema_argument_roles;
use crate::source_structure::SourceStructure;
use crate::source_walk::FrameWalk;

/// Defensive recursion bound for the nested-command search, set to match the
/// compiler analyser's `MAX_BODY_DEPTH` so deeply (but validly) nested code
/// still resolves the command under the cursor. Real source never nests
/// anywhere near this.
pub const MAX_COMMAND_SEARCH_DEPTH: tcl_core_types::RecursionLimit =
    tcl_core_types::RecursionLimit(256);

/// Complete syntax extent of an unchanged standalone segmented command.
/// The shared original-word projection checks the actual source and full lexer
/// configuration; it supplies no analysis, lookup, Native or edit permission.
#[must_use]
pub fn configured_command_span_offsets(
    source: &str,
    command: &SegmentedCommand,
    config: LexerConfig,
) -> Option<(u32, u32)> {
    let words = configured_command_words(source, command, config)?;
    Some((words.first()?.span().start(), words.last()?.span().end()))
}

/// Whole words of an unchanged standalone lexical command under its actual
/// configuration. This is syntax geometry, without analysis or edit authority.
pub fn configured_command_words(
    source: &str,
    command: &SegmentedCommand,
    config: LexerConfig,
) -> Option<Vec<tcl_lexer::NativeWord>> {
    // The snapshot constructor assumes lexer-owned spans. Reject incompatible
    // standalone geometry before borrowing any original token content.
    source.get(command.span.as_range())?;
    for token in command.argv.iter().chain(&command.all_tokens).chain(
        command
            .word_fragments
            .iter()
            .flatten()
            .map(|part| &part.token),
    ) {
        source
            .get(token.span.as_range())?
            .get(usize::from(token.content_offset)..)?;
    }
    let tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        config,
        command,
    );
    tokens.original_words_match_argv_text().then_some(())?;
    tcl_compiler::registry_invocation::original_native_compiler_words(
        &tcl_lexer::SourceImage::document(source),
        tokens.words(),
        command.argv.first()?.span.start(),
        config,
    )
}

/// Select the innermost command in the authentic original source structure.
/// Body and lambda extents come from the shared source-role owner. This
/// geometry supplies no execution, frame, store, motion or edit permission.
#[must_use]
pub fn find_original_command_at(
    source: &str,
    cursor: u32,
    analysis: &AnalysisResult,
) -> Option<SegmentedCommand> {
    let walk = FrameWalk::new(source, analysis)?;
    let config = analysis.body_lexer_config?;
    let structure = SourceStructure::capture(source, Some(analysis), config)?;
    let mut selected: Option<SegmentedCommand> = None;
    let mut selected_width = u32::MAX;
    for command in structure.into_commands() {
        if cursor < command.span.start() {
            continue;
        }
        let (start, end) = walk.command_span_offsets(source, &command)?;
        if cursor < start || cursor > end {
            continue;
        }
        let width = end.checked_sub(start)?;
        if selected.is_none() || width < selected_width {
            selected = Some(command);
            selected_width = width;
        } else if width == selected_width
            && selected.as_ref().is_some_and(|previous| {
                previous.span != command.span || previous.all_tokens != command.all_tokens
            })
        {
            return None;
        }
    }
    selected
}

/// Recursively find the innermost command at byte offset `cursor`.
///
/// Walks into registry-resolved
/// `ArgRole::Body` arguments (proc / when / if / while / foreach
/// bodies, …) so transforms apply inside nested bodies; the innermost
/// match wins.  When `predicate` is `Some(name)`, only a command whose
/// first word equals `name` is returned.
///
/// Body words are re-segmented at their absolute offset
/// ([`segment_commands_with_offset_and_config`]) so the returned command's
/// spans are always in the outer source buffer's offset space — the caller
/// can slice `source` with them directly.
///
/// `config` is the document's [`LexerConfig`] — every re-segmentation this
/// walk performs, at any nesting depth, lexes under it rather than the
/// default grammar.
#[must_use]
pub fn find_command_at(
    source: &str,
    cursor: u32,
    predicate: Option<&str>,
    registry: FactView<'_>,
    config: LexerConfig,
) -> Option<SegmentedCommand> {
    let source_owner = standalone_source_registry_context(source, registry, config);
    find_command_at_inner(
        &FindCtx {
            full: source,
            cursor,
            predicate,
            registry,
            config,
            source_owner: source_owner.as_ref(),
        },
        source,
        0,
        0,
    )
}

/// Recursively walk every command in `source`, including those nested inside
/// registry-resolved body arguments (proc / when / if / while / foreach
/// bodies, …). Returns `(texts, line, character)` per command — `texts` is the
/// command's words (name first), `(line, character)` is the 0-based
/// (UTF-16-counted) position of its start.
///
/// `config` is the document's [`LexerConfig`], threaded into every
/// re-segmentation the walk performs. The initial document keeps its file
/// policy; every genuine body descent selects [`LexerConfig::nested`].
#[must_use]
pub fn walk_commands(
    source: &str,
    registry: FactView<'_>,
    config: LexerConfig,
) -> Vec<(Vec<String>, u32, u32)> {
    let line_index = LineIndex::new(source);
    let source_owner = standalone_source_registry_context(source, registry, config);
    let mut out = Vec::new();
    walk_commands_inner(
        &WalkCtx {
            full: source,
            registry,
            config,
            source_owner: source_owner.as_ref(),
            line_index: &line_index,
        },
        source,
        0,
        0,
        &mut out,
    );
    out
}

/// What a nested-command walk carries unchanged through its recursion:
/// the whole document, the registry that classifies body words, the
/// document's lexer config and its line index.
struct WalkCtx<'a> {
    full: &'a str,
    registry: FactView<'a>,
    config: LexerConfig,
    source_owner: Option<
        &'a tcl_compiler::registry_invocation::source_structure::OriginalSourceRegistryContext,
    >,
    line_index: &'a LineIndex,
}

fn walk_commands_inner(
    ctx: &WalkCtx<'_>,
    slice: &str,
    offset: u32,
    depth: u32,
    out: &mut Vec<(Vec<String>, u32, u32)>,
) {
    if MAX_COMMAND_SEARCH_DEPTH.exceeded(depth) {
        return;
    }
    for cmd in segment_commands_with_offset_and_config(slice, offset, ctx.config.at_depth(depth)) {
        let pos = ctx.line_index.position_at_utf16(cmd.span.start(), ctx.full);
        out.push((cmd.texts.clone(), pos.line, pos.character.get()));
        // Spans here are absolute into `full` (the segmenter was given
        // `offset`), so the lambda splitter reads from `full` too.
        let bodies = ctx.source_owner.map_or_else(
            || body_words(ctx.full, &cmd, ctx.registry, ctx.config.at_depth(depth)),
            |owner| body_words_with_owner(ctx.full, &cmd, owner),
        );
        for body in bodies {
            let Some(body_slice) = ctx
                .full
                .get(body.inner_start as usize..body.inner_end as usize)
            else {
                continue;
            };
            walk_commands_inner(ctx, body_slice, body.inner_start, depth + 1, out);
        }
    }
}

/// Unchanged source and selection state of a standalone lexical cursor walk.
struct FindCtx<'a> {
    full: &'a str,
    cursor: u32,
    predicate: Option<&'a str>,
    registry: FactView<'a>,
    config: LexerConfig,
    source_owner: Option<
        &'a tcl_compiler::registry_invocation::source_structure::OriginalSourceRegistryContext,
    >,
}

fn find_command_at_inner(
    ctx: &FindCtx<'_>,
    region: &str,
    offset: u32,
    depth: u32,
) -> Option<SegmentedCommand> {
    if MAX_COMMAND_SEARCH_DEPTH.exceeded(depth) {
        return None;
    }
    for cmd in segment_commands_with_offset_and_config(region, offset, ctx.config.at_depth(depth)) {
        if ctx.cursor < cmd.span.start() {
            continue;
        }
        let (cmd_start, cmd_end) =
            configured_command_span_offsets(ctx.full, &cmd, ctx.config.at_depth(depth))?;
        if ctx.cursor < cmd_start || ctx.cursor > cmd_end {
            continue;
        }
        let selected = ctx.source_owner.and_then(|owner| owner.words(&cmd));
        let bodies = ctx.source_owner.map_or_else(
            || body_words(ctx.full, &cmd, ctx.registry, ctx.config.at_depth(depth)),
            |owner| body_words_with_owner(ctx.full, &cmd, owner),
        );
        for body in bodies {
            let body_slice = ctx
                .full
                .get(body.inner_start as usize..body.inner_end as usize)?;
            if let Some(inner) = find_command_at_inner(ctx, body_slice, body.inner_start, depth + 1)
            {
                return Some(inner);
            }
        }
        if ctx.predicate.is_none_or(|name| {
            selected
                .as_ref()
                .map_or_else(|| cmd.name() == name, |words| words.command() == name)
        }) {
            return Some(cmd);
        }
    }
    None
}

/// A registry-resolved body word and the byte range of its interior
/// (delimiters excluded) in the outer source buffer.
struct BodyWord {
    inner_start: u32,
    inner_end: u32,
}

/// Retain the actual Registry profile and caller's full configuration once.
/// This is a standalone source interpretation, not an analysed runtime world.
fn standalone_source_registry_context(
    source: &str,
    registry: FactView<'_>,
    config: LexerConfig,
) -> Option<tcl_compiler::registry_invocation::source_structure::OriginalSourceRegistryContext> {
    let profile = registry.profile()?;
    let context = tcl_registry::model::ingress::static_context_for_profile(profile)
        .with_command_store(registry.snapshot().shared_registry());
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::new(context),
        config,
    );
    Some(
        tcl_compiler::registry_invocation::source_structure::OriginalSourceRegistryContext::capture(
            source, input,
        ),
    )
}

/// Standalone lexical helper; a profileless Registry supplies conditional roles.
fn body_words(
    source: &str,
    cmd: &SegmentedCommand,
    registry: FactView<'_>,
    config: LexerConfig,
) -> Vec<BodyWord> {
    standalone_source_registry_context(source, registry, config).map_or_else(
        || body_words_with_registry_schema(source, cmd, registry, config),
        |owner| body_words_with_owner(source, cmd, &owner),
    )
}

fn body_words_with_owner(
    source: &str,
    cmd: &SegmentedCommand,
    owner: &tcl_compiler::registry_invocation::source_structure::OriginalSourceRegistryContext,
) -> Vec<BodyWord> {
    let Some(words) = owner.words(cmd) else {
        return Vec::new();
    };
    let context = owner.editing_input().context_registry();
    let Some(Some(roles)) = words.with_source_schema(&context, schema_argument_roles) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (argument, role) in roles {
        let Some(word) = words
            .operands()
            .get(argument)
            .and_then(Option::as_ref)
            .and_then(|operand| operand.word())
        else {
            continue;
        };
        if word.image().bytes() != source.as_bytes() {
            continue;
        }
        push_role_body_word(&mut out, word, role);
    }
    out
}

fn body_words_with_registry_schema(
    source: &str,
    cmd: &SegmentedCommand,
    registry: FactView<'_>,
    config: LexerConfig,
) -> Vec<BodyWord> {
    let tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        config,
        cmd,
    );
    if !tokens.original_words_match_argv_text() {
        return Vec::new();
    }
    let Some(words) = configured_command_words(source, cmd, config) else {
        return Vec::new();
    };
    let Some(head) = words
        .first()
        .and_then(tcl_syntax::word_rules::original_static_word_unicode_value)
        .and_then(|value| String::from_utf8(value).ok())
    else {
        return Vec::new();
    };
    let arguments = tokens
        .words()
        .iter()
        .skip(1)
        .map(tcl_compiler::registry_invocation::invocation_word)
        .collect::<Vec<_>>();
    let Some(roles) = registry.arg_role_assignments_words(
        &head,
        tcl_registry::InvocationArguments::structured(&arguments),
        &[ArgRole::Body, ArgRole::LambdaLiteral],
    ) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (argument, role) in roles {
        let Some(word) = words.get(argument + 1) else {
            continue;
        };
        push_role_body_word(&mut out, word, role);
    }
    out
}

fn push_role_body_word(out: &mut Vec<BodyWord>, word: &tcl_lexer::NativeWord, role: ArgRole) {
    if word.group().expand {
        return;
    }
    if role == ArgRole::Body {
        if word.group().kind != tcl_lexer::WordKind::Braced {
            return;
        }
        let Ok(content) = word.content_span() else {
            return;
        };
        push_body_word(out, content.start(), content.end());
    } else if role == ArgRole::LambdaLiteral {
        let Some(body) = tcl_compiler::lambda_literal::split_original_lambda_literal(word)
            .and_then(|elements| elements.braced_body())
        else {
            return;
        };
        push_body_word(out, body.start(), body.end());
    }
}

/// Record a descendable interior range, skipping an empty one (nothing to
/// descend into).
fn push_body_word(out: &mut Vec<BodyWord>, inner_start: u32, inner_end: u32) {
    if inner_end > inner_start {
        out.push(BodyWord {
            inner_start,
            inner_end,
        });
    }
}
