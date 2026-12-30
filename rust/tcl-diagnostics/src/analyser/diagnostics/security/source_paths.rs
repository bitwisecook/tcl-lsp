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

//! Existing channel/file advice from selected original path operands.

use crate::analyser::DiagnosticSubject;
use crate::analyser::diagnostic_registry::{
    OriginalDiagnosticInvocation, RegistrySourceDiagnosticKind,
};
use crate::analyser::state::Analyser;
use crate::analyser::types::{Diagnostic, Severity};
use tcl_core_types::DiagCode;
use tcl_registry::Traits;

/// Declared post-head sink ordinals retain the command descriptor's coordinate,
/// including captured prefixes. Access/permission operands do not influence
/// pipeline classification. No current channel is established.
fn channel_path_arguments(schema: &tcl_registry::ResolvedInvocation<'_, '_>) -> Option<Vec<usize>> {
    if !schema.semantics.traits.contains(Traits::OPENS_CHANNEL)
        || schema.semantics.traits.contains(Traits::TAINT_SOURCE)
    {
        return None;
    }
    let count = schema.words.arguments().exact_argv_len()?;
    let selected = schema.authored_source_descriptors();
    Some(
        selected
            .command
            .taint_code_sink_args?
            .iter()
            .map(|&index| usize::from(index))
            .filter(|&index| index < count)
            .collect(),
    )
}

fn source_file_argument(schema: &tcl_registry::ResolvedInvocation<'_, '_>) -> Option<usize> {
    schema.authored_source_file_argument()
}

fn path_arguments(
    schema: &tcl_registry::ResolvedInvocation<'_, '_>,
) -> Vec<(DiagCode, RegistrySourceDiagnosticKind, usize)> {
    let mut positions = channel_path_arguments(schema)
        .unwrap_or_default()
        .into_iter()
        .map(|argument| {
            (
                DiagCode::W103,
                RegistrySourceDiagnosticKind::ChannelPath,
                argument,
            )
        })
        .collect::<Vec<_>>();
    if let Some(argument) = source_file_argument(schema) {
        positions.push((
            DiagCode::W300,
            RegistrySourceDiagnosticKind::SourceFilePath,
            argument,
        ));
    }
    positions
}

/// The literal value assigned to `$name` that reaches the read at `offset`,
/// and where that value starts in the source.
fn reaching_path_assignment<'a>(
    cu: &'a tcl_unit::api::CompilationUnit,
    source: &str,
    word: &str,
    offset: u32,
) -> Option<(&'a str, u32)> {
    let name = word.strip_prefix('$').filter(|name| {
        !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    })?;
    if cu.ir_module.has_dynamic_variable_trace || cu.ir_module.traced_variables.contains(name) {
        return None;
    }
    let function = cu.function_unit_at(offset);
    let symbol = function.ssa.var_symbol(name)?;
    let statements = || {
        function
            .ssa
            .blocks
            .values()
            .flat_map(|block| &block.statements)
    };
    let usage = statements()
        .filter(|statement| {
            function
                .abs_span(statement.statement.span())
                .as_range()
                .contains(&(offset as usize))
        })
        .min_by_key(|statement| statement.statement.span().len())?;
    let version = usage.uses.get(&symbol)?;
    let definition = statements().find(|statement| statement.defs.get(&symbol) == Some(version))?;
    let tcl_binding::command_binding::ir::Statement::AssignValue { value, span, .. } =
        &definition.statement
    else {
        return None;
    };
    let span = function.abs_span(*span);
    let start = u32::try_from(source.get(span.as_range())?.find(value.as_str())?).ok()?;
    Some((value, span.start() + start))
}

/// Whether `command` is `set name value` for the `$name` in `word`.
fn assigns_plain_path(
    command: &tcl_source::segment::SegmentedCommand,
    word: &str,
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    let [head, name, value] = command.texts.as_slice() else {
        return false;
    };
    registry
        .get_for_surface(head, registry.own_surface_query())
        .is_some_and(|spec| spec.lowering_hook == Some(tcl_registry::hooks::LoweringHookId::Set))
        && word.strip_prefix('$') == Some(name)
        && (command.argv[2].kind == tcl_lexer::TokenType::Str || !value.contains(['$', '[', '\\']))
        && tcl_syntax::pipeline::open_pipeline_script(value.as_bytes()).is_none()
}

fn pipeline_prefix(word: &tcl_lexer::NativeWord) -> bool {
    let arena = word.executable_parts();
    arena
        .list(arena.root())
        .first()
        .and_then(|part| arena.text(part))
        .is_some_and(|text| tcl_syntax::pipeline::open_pipeline_script(text).is_some())
}

/// A proven value is an independent advisory facet; the original source word
/// and captured producer ordinal stay unchanged. Unknown dynamic words keep
/// the existing warning. These findings establish no native channel/file entry.
fn path_diagnostic(
    original: &OriginalDiagnosticInvocation,
    argument: usize,
    kind: RegistrySourceDiagnosticKind,
) -> Option<Diagnostic> {
    let word = original.word(argument)?;
    let command = original.command();
    let value = original.literal(argument);
    let dynamic = super::super::usage::original_word_has_substitution(word);
    let (code, severity, message) = match kind {
        RegistrySourceDiagnosticKind::ChannelPath => {
            if let Some(value) = value {
                tcl_syntax::pipeline::open_pipeline_script(value.as_bytes())?;
                (
                    DiagCode::W103,
                    Severity::Hint,
                    format!(
                        "{command} with a pipeline (\"|\") executes an external command. Ensure the command is not influenced by untrusted input."
                    ),
                )
            } else if dynamic && pipeline_prefix(word) {
                (
                    DiagCode::W103,
                    Severity::Warning,
                    format!(
                        "{command} with a pipeline containing variable/command substitution risks command injection. Validate and sanitize the command before passing to {command}."
                    ),
                )
            } else if dynamic {
                (
                    DiagCode::W103,
                    Severity::Warning,
                    format!(
                        "{command} with a dynamic argument (variable or command substitution): if the value starts with \"|\", it will execute a command pipeline. Validate input or use explicit I/O commands."
                    ),
                )
            } else {
                return None;
            }
        }
        RegistrySourceDiagnosticKind::SourceFilePath if value.is_none() && dynamic => (
            DiagCode::W300,
            Severity::Warning,
            format!(
                "{command} with a dynamic path (variable or command substitution) executes arbitrary Tcl code. Ensure the path is not influenced by untrusted input."
            ),
        ),
        _ => return None,
    };
    let subject = original.subject(kind, Some(argument))?;
    Some(Diagnostic::new(code, word.span(), message, severity).with_subject(subject))
}

impl Analyser {
    pub(in crate::analyser) fn emit_w103_open_pipeline(
        &mut self,
        original: Option<&OriginalDiagnosticInvocation>,
    ) {
        let Some(original) = original else { return };
        if !original.matches_analysis(&self.result, &self.source) {
            return;
        }
        let Some(arguments) = original.with_schema(channel_path_arguments).flatten() else {
            return;
        };
        self.result
            .diagnostics
            .extend(arguments.into_iter().filter_map(|argument| {
                path_diagnostic(
                    original,
                    argument,
                    RegistrySourceDiagnosticKind::ChannelPath,
                )
            }));
    }

    pub(in crate::analyser) fn emit_w300_source_variable(
        &mut self,
        original: Option<&OriginalDiagnosticInvocation>,
    ) {
        let Some(original) = original else { return };
        if !original.matches_analysis(&self.result, &self.source) {
            return;
        }
        let Some(argument) = original.with_schema(source_file_argument).flatten() else {
            return;
        };
        self.result.diagnostics.extend(path_diagnostic(
            original,
            argument,
            RegistrySourceDiagnosticKind::SourceFilePath,
        ));
    }

    /// Called after the whole-CU `WordIndex` proves an original written value at
    /// its authentic source point. Missing/stale CUs retain the old warning;
    /// captures never borrow the calling site's value proof.
    pub(in crate::analyser) fn refine_original_path_arguments(
        &mut self,
        written: &OriginalDiagnosticInvocation,
        projected: &OriginalDiagnosticInvocation,
    ) {
        if written.words() != projected.words()
            || !projected.matches_analysis(&self.result, &self.source)
        {
            return;
        }
        let (Some(written_positions), Some(positions)) = (
            written.with_schema(path_arguments),
            projected.with_schema(path_arguments),
        ) else {
            return;
        };
        for (code, kind, argument) in positions {
            let value_proven = projected
                .supplemental_literals()
                .iter()
                .any(|(ordinal, _)| *ordinal == argument);
            if !value_proven && written_positions.contains(&(code, kind, argument)) {
                continue;
            }

            self.result.diagnostics.retain(|diagnostic| !(diagnostic.code == code
                && matches!(diagnostic.subject(), Some(DiagnosticSubject::RegistrySource(subject))
                    if subject.kind() == kind && subject.words() == written.words()
                        && subject.argument() == Some(argument))));
            self.result
                .diagnostics
                .extend(path_diagnostic(projected, argument, kind));
        }
    }

    /// A path that the command just before sets to a literal one, or a
    /// normalised path, alone or joined with literal file name components,
    /// cannot start with the `|` that selects a pipeline open.
    pub(in crate::analyser) fn refine_w103_paths(
        &mut self,
        cu: &tcl_unit::api::CompilationUnit,
        registry: tcl_registry::facts::FactView<'_>,
    ) {
        // Tcl 8.4 tilde expansion can carry the home directory's leading
        // character into the normalised result.
        let normalises = self.profile.runtime_base != Some(tcl_dialect::TclVersion::V8_4);
        let safe: Vec<_> = self
            .result
            .diagnostics
            .iter()
            .filter(|finding| {
                finding.code == DiagCode::W103
                    && finding.severity == Severity::Warning
                    && (self.literal_channel_path(finding, cu, registry)
                        || normalises && self.normalised_channel_path(finding, cu, registry))
            })
            .map(|finding| finding.span)
            .collect();
        self.result
            .diagnostics
            .retain(|finding| finding.code != DiagCode::W103 || !safe.contains(&finding.span));
    }

    fn literal_channel_path(
        &self,
        finding: &Diagnostic,
        cu: &tcl_unit::api::CompilationUnit,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> bool {
        let Some(DiagnosticSubject::RegistrySource(subject)) = finding.subject() else {
            return false;
        };
        subject
            .argument()
            .and_then(|argument| subject.words().original_argument_word(argument))
            .and_then(|word| {
                Some((
                    self.source.get(word.span().as_range())?,
                    word.span().start(),
                ))
            })
            .is_some_and(|(text, start)| {
                !cu.ir_module.has_dynamic_variable_trace
                    && self.assigned_plain_path_just_before(text, start, registry)
            })
    }

    fn normalised_channel_path(
        &self,
        finding: &Diagnostic,
        cu: &tcl_unit::api::CompilationUnit,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> bool {
        let Some(DiagnosticSubject::RegistrySource(subject)) = finding.subject() else {
            return false;
        };
        let Some(word) = subject
            .argument()
            .and_then(|argument| subject.words().original_argument_word(argument))
        else {
            return false;
        };
        let transform = |call: &OriginalDiagnosticInvocation, colour| {
            let count = call.words().arguments().len();
            let texts: Option<Vec<&str>> = (0..count)
                .map(|argument| {
                    call.literal(argument).or_else(|| {
                        call.word(argument)
                            .and_then(|word| self.source.get(word.span().as_range()))
                    })
                })
                .collect();
            texts.is_some_and(|texts| {
                tcl_registry::taint::taint_transform_for_call(registry, call.command(), &texts)
                    .is_some_and(|actual| actual.contains(colour))
            })
        };
        let normalised = |word: &tcl_lexer::NativeWord| {
            self.original_substitution_call(word)
                .is_some_and(|call| transform(&call, tcl_registry::TaintColour::PATH_NORMALISED))
        };
        if normalised(word) {
            return true;
        }
        let base = match self.original_substitution_call(word) {
            Some(call) if transform(&call, tcl_registry::TaintColour::PATH_JOINED) => {
                let count = call.words().arguments().len();
                // An empty normalised base may leave a later component first.
                if count < 2
                    || (2..count).any(|argument| {
                        !call.literal(argument).is_some_and(|component| {
                            component.bytes().all(|b| {
                                b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')
                            })
                        })
                    })
                {
                    return false;
                }
                let Some(base) = call.word(1) else {
                    return false;
                };
                if normalised(base) {
                    return true;
                }
                base.span()
            }
            _ => word.span(),
        };
        let Some(text) = self.source.get(base.as_range()) else {
            return false;
        };
        reaching_path_assignment(cu, &self.source, text, base.start())
            .is_some_and(|(value, start)| self.normalised_text(value, start, registry))
    }

    /// Whether the command ahead of the one at `offset` gives `$name` a literal
    /// that opens no pipeline. The value flow says nothing once a sourced file
    /// may have replaced a command, which this does not rest on.
    fn assigned_plain_path_just_before(
        &self,
        word: &str,
        offset: u32,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> bool {
        let config = self.lexer_config();
        let holds = |span: tcl_lexer::Span| span.as_range().contains(&(offset as usize));
        let mut script = std::borrow::Cow::Borrowed(&*self.source);
        let mut base = 0;
        loop {
            let commands =
                tcl_source::segment::segment_commands_with_offset_and_config(&script, base, config);
            let Some(at) = commands.iter().position(|command| holds(command.span)) else {
                return false;
            };
            let Some((head, args)) = commands[at].texts.split_first() else {
                return false;
            };
            let words: Vec<&str> = args.iter().map(String::as_str).collect();
            let body = registry
                .arg_indices_for_role(head, &words, tcl_registry::ArgRole::Body)
                .into_iter()
                .find(|index| {
                    let token = &commands[at].argv[index + 1];
                    token.kind == tcl_lexer::TokenType::Str && holds(token.span)
                });
            if let Some(index) = body {
                let token = &commands[at].argv[index + 1];
                base = token.span.start() + u32::from(token.content_offset);
                script = std::borrow::Cow::Owned(args[index].clone());
                continue;
            }
            return at
                .checked_sub(1)
                .and_then(|before| commands.get(before))
                .is_some_and(|before| {
                    self.procedures_called(&before.texts[0]).next().is_none()
                        && assigns_plain_path(before, word, registry)
                });
        }
    }

    /// Whether a recorded assignment value is a normalising command substitution.
    fn normalised_text(
        &self,
        word: &str,
        offset: u32,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> bool {
        let Some((head, args)) = tcl_binding::word_subst::parse_command_substitution_with_config(
            word,
            self.lexer_config(),
        ) else {
            return false;
        };
        let Some(head_offset) = word
            .find(&head)
            .and_then(|at| offset.checked_add(u32::try_from(at).ok()?))
        else {
            return false;
        };
        let resolved = self.head_identities.resolve(&head, head_offset).spec_name();
        let refs: Vec<_> = args.iter().map(String::as_str).collect();
        tcl_registry::taint::taint_transform_for_call(registry, resolved, &refs)
            .is_some_and(|actual| actual.contains(tcl_registry::TaintColour::PATH_NORMALISED))
    }
}
