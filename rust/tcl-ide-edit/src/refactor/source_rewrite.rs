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

//! Source correspondence and selected-handler advice are separate from the
//! evaluation, control-flow and inserted-store permissions of a rewrite.

use super::Refactoring;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::source_command::MAX_COMMAND_SEARCH_DEPTH;
use tcl_ide_model::source_walk::FrameWalk;
use tcl_registry::hooks::LoweringHookId;
use tcl_source::segment::SegmentedCommand;

#[derive(Clone, Copy)]
pub enum RewriteObligation {
    ExpressionEvaluation,
    ControlFlowEvaluation,
    FreshStoreAndInsertion,
}

impl RewriteObligation {
    #[must_use]
    pub fn refusal(self, title: &str) -> Refactoring {
        let reason = match self {
            Self::ExpressionEvaluation => {
                "missing-expression-evaluation-equivalence: Bracing requires independently equivalent word and expression evaluation"
            }
            Self::ControlFlowEvaluation => {
                "missing-control-flow-equivalence: Changing branch dispatch requires independently equivalent operand evaluation and selected replacement handlers"
            }
            Self::FreshStoreAndInsertion => {
                "missing-fresh-store-and-insertion: Dictionary conversion requires independent temporary-cell, observer, store, insertion and evaluation permissions"
            }
        };
        Refactoring {
            title: title.to_owned(),
            edits: Vec::new(),
            kind: crate::ActionKind::RefactorRewrite,
            data_group: None,
            disabled: Some(reason.to_owned()),
        }
    }
}

/// An actual same-frame child whose selected source operation is a mapping arm.
/// Its original words retain source geometry, not evaluation or edit permission.
pub struct SourceMappingArm {
    body: tcl_lexer::Span,
    words: tcl_binding::registry_invocation::source_structure::OriginalRegistryWords,
    hook: LoweringHookId,
}

impl SourceMappingArm {
    #[must_use]
    pub fn body_text(&self) -> Option<&str> {
        let word = self.words.original_argument_word(0)?;
        std::str::from_utf8(word.image().bytes().get(self.body.as_range())?).ok()
    }

    /// [`Self::assignment`] when evaluating its value does nothing.
    #[must_use]
    pub fn literal_assignment(&self) -> Option<(Option<String>, String)> {
        let value = usize::from(self.hook == LoweringHookId::Set);
        tcl_syntax::word_rules::original_static_word_unicode_value(
            self.words.original_argument_word(value)?,
        )?;
        self.assignment()
    }

    #[must_use]
    pub fn assignment(&self) -> Option<(Option<String>, String)> {
        let (target, value) = match self.hook {
            LoweringHookId::Set => (
                Some(
                    String::from_utf8(tcl_syntax::word_rules::original_static_word_unicode_value(
                        self.words.original_argument_word(0)?,
                    )?)
                    .ok()?,
                ),
                1,
            ),
            LoweringHookId::Return => (None, 0),
            _ => return None,
        };
        Some((
            target,
            self.words
                .original_argument_word(value)?
                .try_text()
                .ok()?
                .to_owned(),
        ))
    }
}

/// Every body must be represented and select its operation at its own source
/// horizon. Captured operands cannot borrow the current call's written spans.
#[must_use]
pub fn mapping_arms(
    walk: &FrameWalk<'_>,
    source: &str,
    command: &SegmentedCommand,
) -> Option<Vec<SourceMappingArm>> {
    let regions = walk.same_frame_regions(source, command);
    if regions.is_empty() || !walk.complete() {
        return None;
    }
    let mut arms = Vec::with_capacity(regions.len());
    for (start, end) in regions {
        let commands = walk.segment_nested(source.get(start..end)?, u32::try_from(start).ok()?);
        let [command] = commands.as_slice() else {
            return None;
        };
        let words = walk.source_words(source, command)?;
        if words.origins().iter().enumerate().skip(1).any(|(index, origin)| {
            !matches!(origin, tcl_binding::registry_invocation::InvocationWordOrigin::Written(written) if *written == index)
        }) {
            return None;
        }
        let hook = words.with_source_schema(&walk.source_context(), |schema| {
            schema.semantics.lowering_hook
        })??;
        match (hook, words.arguments().len()) {
            (LoweringHookId::Set, 2) | (LoweringHookId::Return, 1) => {}
            _ => return None,
        }
        arms.push(SourceMappingArm {
            body: tcl_lexer::Span::new(u32::try_from(start).ok()?, u32::try_from(end).ok()?),
            words,
            hook,
        });
    }
    Some(arms)
}

#[must_use]
pub fn select(
    source: &str,
    cursor: u32,
    analysis: &AnalysisResult,
    hook: LoweringHookId,
    obligation: RewriteObligation,
) -> Option<(SegmentedCommand, Option<RewriteObligation>)> {
    let walk = FrameWalk::new(source, analysis)?;
    let command = original_command_at(&walk, source, source, 0, cursor, hook, 0)?;
    if !walk.complete() {
        return None;
    }
    // Selecting a source handler does not establish evaluation equivalence or
    // fresh-cell/insertion permission; those obligations stand on every
    // profile. An `if` chain over one scalar and its `switch -exact` form
    // differ only in how often the scalar is read (once per condition against
    // once), which a script observes through a read trace and no other way, so
    // that obligation stands only where a trace cannot be ruled out.
    let stands = !matches!(obligation, RewriteObligation::ControlFlowEvaluation)
        || trace_possible(source, analysis, &walk);
    Some((command, stands.then_some(obligation)))
}

/// Whether the document establishes a trace, or holds commands the walk
/// cannot visit and so might.
fn trace_possible(source: &str, analysis: &AnalysisResult, walk: &FrameWalk<'_>) -> bool {
    let mut traced = false;
    let coverage = tcl_ide_model::executable_regions::visit_checked_analysis_executable_commands(
        source,
        analysis,
        &mut |command, _, _| {
            traced |= walk.source_traits(source, command).is_some_and(
                tcl_binding::command_binding::trace_registrations::traits_may_register_trace,
            );
            false
        },
    );
    traced || coverage != tcl_ide_model::executable_regions::PotentialSourceVisit::Complete
}

fn original_command_at(
    walk: &FrameWalk<'_>,
    source: &str,
    region: &str,
    offset: u32,
    cursor: u32,
    hook: LoweringHookId,
    depth: u32,
) -> Option<SegmentedCommand> {
    if MAX_COMMAND_SEARCH_DEPTH.exceeded(depth) {
        return None;
    }
    for command in if depth == 0 {
        walk.segment_document(region)
    } else {
        walk.segment_nested(region, offset)
    } {
        if cursor < command.span.start() {
            continue;
        }
        let (start, end) = walk.command_span_offsets(source, &command)?;
        if cursor < start || cursor > end {
            continue;
        }
        let mut regions = walk.same_frame_regions(source, &command);
        regions.extend(walk.frame_shifted_regions(source, &command));
        for (start, end) in regions {
            let (start32, end32) = (u32::try_from(start).ok()?, u32::try_from(end).ok()?);
            if start32 <= cursor && cursor < end32 {
                return original_command_at(
                    walk,
                    source,
                    source.get(start..end)?,
                    start32,
                    cursor,
                    hook,
                    depth + 1,
                );
            }
        }
        let words = walk.source_words(source, &command)?;
        if words.origins().iter().enumerate().skip(1).any(|(index, origin)| {
            !matches!(origin, tcl_binding::registry_invocation::InvocationWordOrigin::Written(written) if *written == index)
        }) {
            return None;
        }
        if words.with_source_schema(&walk.source_context(), |schema| {
            schema.semantics.lowering_hook == Some(hook)
        }) == Some(true)
        {
            return Some(command);
        }
    }
    None
}

/// Newly authored output words have no original invocation to project. This
/// query retains the current descriptor at the proposal
/// horizon, independently of output execution or insertion permissions.
#[must_use]
pub fn selected_proposed_spec(
    analysis: &AnalysisResult,
    registry: tcl_registry::facts::FactView<'_>,
    at: u32,
    name: &str,
) -> Option<&'static tcl_registry::CommandSpec> {
    let context = analysis.resolved_input.as_ref()?.availability_context();
    let expected = context.resolve_spec(registry, name)?;
    let retained = match analysis.retained_command_realm()?.binding_at(name, at) {
        tcl_binding::realm::RealmBindingFact::Unchanged => true,
        tcl_binding::realm::RealmBindingFact::Command(target) => context
            .resolve_spec(registry, target)
            .is_some_and(|selected| std::ptr::eq(selected, expected)),
        tcl_binding::realm::RealmBindingFact::Rebound => false,
    };
    retained.then_some(expected)
}

/// Preserve authored command words while adding layout around a moved script.
#[must_use]
pub fn reindent_script(body: &str, indent: &str, config: tcl_lexer::LexerConfig) -> Option<String> {
    let original = script_word_spellings(body, config)?;
    let indented = reindent_body(body, indent);
    if script_word_spellings(&indented, config).is_some_and(|words| words == original) {
        Some(indented)
    } else {
        Some(body.to_owned())
    }
}

#[must_use]
pub fn script_word_spellings(
    script: &str,
    config: tcl_lexer::LexerConfig,
) -> Option<Vec<Vec<&str>>> {
    generated_script_words(script, config)?
        .iter()
        .map(|command| {
            command
                .words
                .iter()
                .map(|word| script.get(word.word_span().as_range()))
                .collect()
        })
        .collect()
}

/// Complete words of a proposed script under the selected lexer grammar.
#[must_use]
pub fn generated_script_words(
    script: &str,
    config: tcl_lexer::LexerConfig,
) -> Option<Vec<tcl_lexer::NativeScriptCommandWords>> {
    let words = tcl_lexer::native_script_words_in(
        tcl_lexer::SourceImage::document(script),
        tcl_lexer::Span::new(0, u32::try_from(script.len()).ok()?),
        config,
    )
    .ok()?;
    words.fatal_tail.is_none().then_some(words.commands)
}

/// Re-indent an already-decoded script value to `target_indent`.
/// Literal command-name braces belong to the value and remain present.
/// Empty script values become `"{target_indent}# empty"`; indentation and
/// interior blank-line handling are independent of source-word decoding.
#[must_use]
pub fn reindent_body(body: &str, target_indent: &str) -> String {
    let text = body.trim();
    let lines: Vec<&str> = text.split('\n').collect();
    let min_indent = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min();
    let Some(min_indent) = min_indent else {
        return format!("{target_indent}# empty");
    };
    let mut result: Vec<String> = Vec::new();
    for ln in &lines {
        if ln.trim().is_empty() {
            if !result.is_empty() {
                result.push(String::new());
            }
        } else {
            result.push(format!("{target_indent}{}", &ln[min_indent..]));
        }
    }
    result.join("\n")
}
