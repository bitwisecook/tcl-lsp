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

//! Signature-help provider.
//!
//! Surfaces a single [`SignatureInformation`] for the command
//! whose name appears as the first word of the active command
//! segment at the cursor. The active parameter is derived from a
//! lexer-aware count of arguments in the innermost registry-declared
//! executable region containing the cursor.
//!
//! Native lookup uses the retained complete source, full configuration and
//! Registry, then selects original procedure allocations or retains the same
//! source schema and its conditional availability. Captured alias prefixes
//! occupy arguments without source anchors;
//! expanded arguments retain their own list-child extents. Reporting names
//! render labels without supplying lookup identity. Explicit lexical advice
//! keeps its independent source declaration lookup.
//!
//! Braced data remains part of its containing command, while registry-declared
//! script bodies, clause actions, lambdas, definition members, and live
//! command substitutions establish nested command contexts. Rich doc-comment
//! rendering is not done — the summary is surfaced verbatim.

use tcl_binding::declarations::{MethodDef, ProcDef};
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_names::call_resolution::{
    CallResolution, program_forced_import_abstains, resolve_called_proc,
};
use tcl_ide_names::called_constructor::called_constructor_at;
use tcl_ide_names::next_dispatch::next_dispatch_method_at;
use tcl_ide_names::object_dispatch::declared_self_dispatch_at;
use tcl_ide_names::receiver_identity::method_at_cursor;
use tcl_model::procedure::ParamDef;
use tcl_registry::facts::FactView;

/// One element in a signature's parameter list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParameterInformation {
    /// Parameter label as shown in the signature
    /// (e.g. `name` or `{count 1}`).
    pub label: String,
}

/// One signature in a signature-help response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureInformation {
    /// Full label of the signature (e.g. `proc ::greet name`).
    pub label: String,
    /// Parameter list in declaration order.
    pub parameters: Vec<ParameterInformation>,
    /// Optional documentation body (markdown).  `None` when no
    /// doc-comment was harvested.
    pub documentation: Option<String>,
}

/// Signature-help response — one or more signatures plus
/// the index of the active one and the active parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureHelp {
    /// Signatures to surface to the editor.
    pub signatures: Vec<SignatureInformation>,
    /// Index of the active signature (0-based).
    pub active_signature: u32,
    /// Index of the active parameter (0-based) within the
    /// active signature.
    pub active_parameter: u32,
}

/// Per-request controls for signature-help rendering.
#[derive(Debug, Clone, Copy, Default)]
pub struct SignatureHelpOptions<'a> {
    /// Canonical qualified registry command names whose built-in signature
    /// should not be shown (for example `::set`). Canonicalisation belongs to
    /// [`tcl_syntax::naming::normalise_qualified_name`].
    /// User-defined procs keep their signatures even when they have the same
    /// written name, because Tcl resolves those before the registry fallback.
    pub disabled_builtin_commands: &'a [String],
}

/// Compute signature help at a zero-based line and UTF-16 column.
///
/// Returns `None` if the cursor is outside a recognised argument position or
/// the command has no available signature. Supplying `registry` enables
/// built-in signatures from the retained registry after user-proc lookup.
#[must_use]
pub fn signature_help(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    registry: Option<FactView<'_>>,
) -> Option<SignatureHelp> {
    signature_help_in_program(
        source,
        line,
        character,
        analysis,
        CallResolution {
            registry,
            program: None,
        },
    )
}

/// Compute signature help with the caller's whole-program export view.
///
/// An export in another file can make a forced import shadow a local
/// procedure. The export view lets signature help suppress the local advice.
#[must_use]
pub fn signature_help_in_program(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    resolution: CallResolution<'_>,
) -> Option<SignatureHelp> {
    signature_help_in_program_with_options(
        source,
        line,
        character,
        analysis,
        resolution,
        SignatureHelpOptions::default(),
    )
}

/// [`signature_help_in_program`] with per-request rendering controls.
#[must_use]
pub fn signature_help_in_program_with_options(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    resolution: CallResolution<'_>,
    options: SignatureHelpOptions<'_>,
) -> Option<SignatureHelp> {
    let structural_registry = analysis.resolved_registry()?;
    let context =
        command_context_with_args(source, line, character, analysis, structural_registry)?;
    let command = &context.command;
    let active_param = context.active_parameter;
    let call_offset = context.cursor.head_span().start();
    if program_forced_import_abstains(analysis, resolution.program, call_offset) {
        return None;
    }
    if analysis.allows_retained_logical_declaration_advice() {
        if let Some(call) =
            tcl_binding::registry_invocation::source_structure::source_logical_procedure_call_at(
                source,
                analysis,
                call_offset,
            )
        {
            let header = call.declaration(analysis)?;
            let active = call.active_parameter_for_cursor(&context.cursor)?;
            return logical_proc_signature_help(
                header,
                active,
                call.has_unresolved_applicability(),
            );
        }
    } else if let Some(proc_def) =
        resolve_called_proc(analysis, source, "", command, call_offset, resolution)
    {
        return Some(proc_signature_help(proc_def, active_param));
    }
    if let Some(help) = method_signature_help(source, analysis, &context, resolution) {
        return Some(help);
    }
    resolution.registry?;
    if let Some(words) = &context.source_words {
        return source_signature_help(analysis, words, &context, options);
    }
    let command = context.incomplete_body_command.as_deref()?;
    let generation = analysis.resolved_input.as_ref()?.context_registry();
    let spec = generation
        .context()
        .resolve_spec(generation.commands().facts(), command)?;
    if options
        .disabled_builtin_commands
        .contains(&tcl_syntax::naming::normalise_qualified_name(spec.name))
    {
        return None;
    }
    let mut help = builtin_signature_help(spec, context.active_parameter)?;
    for signature in &mut help.signatures {
        signature
            .documentation
            .get_or_insert_with(String::new)
            .push_str("\n\n_Source documentation; command availability is unresolved._");
    }
    Some(help)
}

/// Render the same original argv's source schema in its retained availability
/// generation. Conditional advice cannot establish Native target selection.
fn source_signature_help(
    analysis: &AnalysisResult,
    words: &tcl_ide_model::original_invocation::OriginalRegistryWords,
    command: &SignatureCommandContext,
    options: SignatureHelpOptions<'_>,
) -> Option<SignatureHelp> {
    // naming.consumer.original-signature-schema-rendering
    // docs/design/analysis/name-resolution-proofs/original-signature-schema-rendering.md
    let generation = analysis.resolved_input.as_ref()?.context_registry();
    let mut help = words
        .with_source_schema(&generation, |schema| {
            let spec = generation
                .context()
                .resolve_spec(generation.commands().facts(), schema.canonical_command)?;
            if options
                .disabled_builtin_commands
                .contains(&tcl_syntax::naming::normalise_qualified_name(spec.name))
            {
                return None;
            }
            if !spec.subcommands.is_empty() && command.argument_count != 0 {
                let selected = schema.subcommand.resolved()?;
                let sub = generation
                    .context()
                    .available_subcommands(spec)
                    .into_iter()
                    .find(|sub| {
                        sub.name == selected.canonical_name
                            && sub.available_for_version(
                                schema.semantics.options.availability.package_version,
                            )
                    })?;
                return subcommand_signature_help(
                    &command.command,
                    sub,
                    command.active_parameter.saturating_sub(1),
                );
            }
            builtin_signature_help(spec, command.active_parameter)
        })
        .flatten()?;
    if !matches!(
        words.source,
        tcl_ide_model::original_invocation::OriginalRegistrySource::Selected
    ) {
        for signature in &mut help.signatures {
            let documentation = signature.documentation.get_or_insert_with(String::new);
            documentation
                .push_str("\n\n_Source documentation; command availability is unresolved._");
        }
    }
    Some(help)
}

/// Lexer-driven command-context detection.
///
/// Returns `(command_name, args, active_parameter_index)` for
/// the active command segment at `(line, character)`.  The
/// "active segment" is the run of words from the most recent
/// command boundary (start of source, `\n`, `;`, or
/// `{ … }`-body opener) up to the cursor.
///
/// Segmentation rules:
///
/// * Continuation lines (`\<newline>` and unclosed `{…}` /
///   `[…]` bodies) are part of the same segment.
/// * `;` resets the segment so multiple commands on one line
///   each have their own context.
/// * Comments are skipped.
///
/// `args` is the list of already-typed argument tokens
/// (everything after the command head) — used by
/// subcommand-aware signature help to dispatch on `args[0]`.
struct SignatureCommandContext {
    command: String,
    /// The written word after the head: a method call's selector.
    selector: Option<(tcl_lexer::Span, String)>,
    source_words: Option<tcl_ide_model::original_invocation::OriginalRegistryWords>,
    incomplete_body_command: Option<String>,
    cursor: tcl_lexer::word_parts::ArgumentCursor,
    argument_count: usize,
    active_parameter: u32,
}

fn command_context_with_args(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    registry: FactView<'_>,
) -> Option<SignatureCommandContext> {
    let position = tcl_ide_model::original_context::CurrentSourcePosition::capture(
        source, analysis, line, character,
    )?;
    let cursor_offset = position.offset();
    let profile = analysis.resolved_profile()?;
    let config = analysis.body_lexer_config?;
    let identities = analysis.retained_command_realm()?;
    let region = tcl_ide_model::executable_regions::innermost_analysis_executable_region_at(
        source,
        analysis,
        registry,
        cursor_offset as usize,
    )?;
    let base = u32::try_from(region.start).ok()?;
    let extent = tcl_lexer::Span::new(base, u32::try_from(region.end).ok()?);
    let local_config = config.at_depth(region.depth);
    let image = tcl_lexer::SourceImage::document(source);
    let cursor =
        tcl_lexer::word_parts::argument_cursor_in(&image, extent, cursor_offset, local_config)
            .ok()??;
    if !cursor.matches_source(&image, extent, local_config) {
        return None;
    }
    let (head, head_offset) = (cursor.head_word(), cursor.head_span().start());
    let at_new_word = cursor.is_empty_boundary();
    let active_param = u32::try_from(cursor.word_index().checked_sub(1)?).ok()?;
    let arg_token_count = cursor.written_word_count().saturating_sub(1);
    let command = signature_command_name(head, profile, local_config)?;
    let mut source_words = None;
    let mut incomplete_body_command = None;
    let selector;
    let mut argument_count = arg_token_count;
    let mut active_parameter = active_param;
    {
        let segments = tcl_source::segment::segment_commands_with_offset_and_config(
            source.get(region.start..region.end)?,
            base,
            local_config,
        );
        let segment = segments.iter().find(|segment| {
            segment.span.start() == head_offset && segment.span.end() <= cursor.command_span().end()
        })?;
        let word = segment.argv.get(1).map(|word| word.span);
        selector = word.zip(segment.texts.get(1).cloned());
        let mut original = tcl_binding::command_binding::ir::CommandTokens::from_segmented(
            &tcl_lexer::SourceMap::new(source),
            config,
            segment,
        );
        identities.stamp_original_tokens(&mut original);
        let effective = tcl_binding::registry_invocation::effective_command_words(&original);
        if let Some(effective) = effective {
            let wanted = usize::try_from(active_param).ok()?.checked_add(1)?;
            active_parameter = tcl_ide_model::original_invocation::effective_argument_at(
                &original,
                &effective,
                wanted,
                cursor_offset,
            )
            .or_else(|| {
                (at_new_word && wanted == segment.argv.len())
                    .then(|| u32::try_from(effective.origins.len().saturating_sub(1)).ok())
                    .flatten()
            })?;
        }
        let selected =
            tcl_ide_model::original_invocation::source_registry_words(source, analysis, segment);
        if let Some(selected) = selected {
            let wanted = usize::try_from(active_param).ok()?.checked_add(1)?;
            active_parameter =
                selected
                    .active_argument_at(wanted, cursor_offset)
                    .or_else(|| {
                        (at_new_word && wanted == segment.argv.len())
                            .then(|| u32::try_from(selected.arguments.len()).ok())
                            .flatten()
                    })?;
            argument_count = selected.arguments.len();
            source_words = Some(selected);
        } else if arg_token_count == 0 && at_new_word {
            incomplete_body_command = tcl_binding::registry_invocation::original_incomplete_body_registry_invocation_assistance(
                registry,
                identities,
                &original,
            )
            .and_then(|assistance| {
                let selected = assistance.unanimous_command_words()?;
                (selected.effective().words.len() == 1).then(|| selected.command().to_owned())
            });
        }
    }
    Some(SignatureCommandContext {
        command,
        selector,
        source_words,
        incomplete_body_command,
        cursor,
        argument_count,
        active_parameter,
    })
}

fn signature_command_name(
    head: &tcl_lexer::NativeWord,
    profile: &'static tcl_dialect::DialectProfile,
    local_config: tcl_lexer::LexerConfig,
) -> Option<String> {
    let policy = tcl_native_model::InvocationDialect::of_profile(profile).authored_name_policy();
    let name_key = policy.and_then(|policy| {
        tcl_names::word::SignatureSourceNameKey::from_original_native_word(
            head,
            tcl_syntax::word_rules::WordValueRules::from_config(&local_config),
            policy,
        )
    });
    let command = name_key
        .as_ref()
        .and_then(|key| key.display())
        .unwrap_or(head.try_text().ok()?)
        .to_owned();
    Some(command)
}

/// Render signature help for a `command subcommand` form.
///
/// Uses the subcommand's `synopsis` as the signature label and
/// `detail` as the documentation.  Parameters are the
/// whitespace-separated tokens of the synopsis after the
/// leading command + subcommand pair.
fn subcommand_signature_help(
    command: &str,
    sub: &tcl_registry::SubCommand,
    active_param: u32,
) -> Option<SignatureHelp> {
    // The synopsis typically reads like `"string length string"`
    // — first token is the command, second is the subcommand
    // name, remaining tokens are parameters.
    let synopsis = sub.synopsis;
    let mut tokens = synopsis.split_whitespace();
    tokens.next()?; // command word
    tokens.next()?; // subcommand word
    let parameters: Vec<ParameterInformation> = tokens
        .map(|t| ParameterInformation {
            label: t.to_owned(),
        })
        .collect();

    let active_parameter = if parameters.is_empty() {
        0
    } else {
        let max_idx = u32::try_from(parameters.len() - 1).unwrap_or(0);
        active_param.min(max_idx)
    };

    let documentation = if sub.detail.is_empty() {
        None
    } else {
        Some(sub.detail.to_owned())
    };

    let label = if synopsis.is_empty() {
        format!("{command} {}", sub.name)
    } else {
        synopsis.to_owned()
    };

    Some(SignatureHelp {
        signatures: vec![SignatureInformation {
            label,
            parameters,
            documentation,
        }],
        active_signature: 0,
        active_parameter,
    })
}

/// Source formals and labels come from the genuine selected original header,
/// independently of mutable reporting name/parameter maps. This is descriptive
/// Logical advice; no formal cell, accepted arity or entered frame follows.
fn logical_proc_signature_help(
    header: &tcl_binding::declarations::LogicalSourceProcedureDeclaration,
    active_param: u32,
    unresolved: bool,
) -> Option<SignatureHelp> {
    let coordinate = header.source_candidate_coordinate()?;
    let name = std::str::from_utf8(coordinate.simple.as_bytes()).ok()?;
    let formals = header.original_source_formals()?;
    let mut parameters = Vec::with_capacity(formals.len());
    let mut labels = Vec::with_capacity(formals.len());
    for formal in formals {
        if let Some(default) = &formal.default {
            parameters.push(ParameterInformation {
                label: format!("?{}?", formal.name),
            });
            labels.push(format!("?{} {}?", formal.name, default));
        } else {
            parameters.push(ParameterInformation {
                label: formal.name.clone(),
            });
            labels.push(formal.name.clone());
        }
    }
    let label = if labels.is_empty() {
        name.to_owned()
    } else {
        format!("{name} {}", labels.join(" "))
    };
    let active_parameter =
        active_param.min(u32::try_from(parameters.len().saturating_sub(1)).ok()?);
    let mut documentation = header.metadata().doc.clone();
    if !documentation.is_empty() {
        documentation.push_str("\n\n");
    }
    documentation.push_str(if unresolved {
        "_Source signature; target applicability is unresolved._"
    } else {
        "_Source signature; no entered procedure or formal binding is established._"
    });
    Some(SignatureHelp {
        signatures: vec![SignatureInformation {
            label,
            parameters,
            documentation: Some(documentation),
        }],
        active_signature: 0,
        active_parameter,
    })
}

/// Render signature help for a built-in command spec.
///
/// Uses the first entry of `spec.hover.synopsis` as the
/// signature label.  Parameters are whitespace-separated
/// tokens after the leading command word in that synopsis.
/// Returns `None` when the spec has no hover record or the
/// synopsis is empty.
fn builtin_signature_help(
    spec: &tcl_registry::CommandSpec,
    active_param: u32,
) -> Option<SignatureHelp> {
    let hover = spec.hover.as_ref()?;
    let synopsis_line = *hover.synopsis.first()?;

    // The leading token of the synopsis is the command word
    // itself ("puts"); everything after it is a parameter
    // token (including bracketed optionals like
    // `?-nonewline?`).
    let mut tokens = synopsis_line.split_whitespace();
    tokens.next()?;
    let parameters: Vec<ParameterInformation> = tokens
        .map(|t| ParameterInformation {
            label: t.to_owned(),
        })
        .collect();

    let active_parameter = if parameters.is_empty() {
        0
    } else {
        let max_idx = u32::try_from(parameters.len() - 1).unwrap_or(0);
        active_param.min(max_idx)
    };

    // Signature documentation renders the fuller hover text (summary +
    // extended snippet) that hover itself omits, so e.g. `set`
    // surfaces its "With one argument…" description.
    let mut doc_parts: Vec<&str> = Vec::new();
    if !hover.summary.is_empty() {
        doc_parts.push(hover.summary);
    }
    if !hover.snippet.is_empty() {
        doc_parts.push(hover.snippet);
    }
    let documentation = (!doc_parts.is_empty()).then(|| doc_parts.join("\n\n"));

    Some(SignatureHelp {
        signatures: vec![SignatureInformation {
            label: synopsis_line.to_owned(),
            parameters,
            documentation,
        }],
        active_signature: 0,
        active_parameter,
    })
}

/// Signature help for `$object method ...`, `Class new ...` and `next ...`,
/// which read the receiver as hover does.
fn method_signature_help(
    source: &str,
    analysis: &AnalysisResult,
    context: &SignatureCommandContext,
    resolution: CallResolution<'_>,
) -> Option<SignatureHelp> {
    let named;
    let view = if analysis.allows_lexical_declaration_advice() {
        analysis
    } else {
        named = analysis.for_name_advice();
        &named
    };
    let head = context.cursor.head_span().start();
    if let Some(next) = next_dispatch_method_at(source, view, head) {
        let active = context
            .active_parameter
            .checked_sub(next.names_class.into())?;
        return Some(member_signature_help(
            &context.command,
            &next.method,
            active,
        ));
    }
    let (selector, word) = context.selector.as_ref()?;
    let active = context.active_parameter.checked_sub(1)?;
    if let Some(selected) = method_at_cursor(view, source, selector.start()) {
        return Some(member_signature_help(word, selected.method(), active));
    }
    if let Some((_, _, method)) = declared_self_dispatch_at(source, view, selector.start()) {
        return Some(member_signature_help(word, method, active));
    }
    let called = called_constructor_at(source, view, resolution, selector.start())?;
    let active = context
        .active_parameter
        .checked_sub(called.manufacturer.constructor_args_from.into())?;
    let call = match called.manufacturer.names_instance_at {
        Some(_) => format!("{} {word} objectName", context.command),
        None => format!("{} {word}", context.command),
    };
    Some(member_signature_help(&call, called.constructor, active))
}

fn member_signature_help(call: &str, method: &MethodDef, active_param: u32) -> SignatureHelp {
    formal_signature_help(call, &method.params, &method.doc, active_param)
}

fn proc_signature_help(proc_def: &ProcDef, active_param: u32) -> SignatureHelp {
    formal_signature_help(
        &proc_def.name,
        &proc_def.params,
        &proc_def.doc,
        active_param,
    )
}

fn formal_signature_help(
    name: &str,
    params: &[ParamDef],
    doc: &str,
    active_param: u32,
) -> SignatureHelp {
    // Optional (defaulted) params show
    // as `?name?` in the parameter list and `?name default?` in the signature
    // label, which itself is `<short-name> <params>` (no `proc` prefix, short
    // — not qualified — name).
    let mut parameters: Vec<ParameterInformation> = Vec::with_capacity(params.len());
    let mut label_parts: Vec<String> = Vec::with_capacity(params.len());
    for p in params {
        if p.has_default {
            let default = p.default_value.as_deref().unwrap_or("");
            parameters.push(ParameterInformation {
                label: format!("?{}?", p.name),
            });
            label_parts.push(format!("?{} {}?", p.name, default));
        } else {
            parameters.push(ParameterInformation {
                label: p.name.clone(),
            });
            label_parts.push(p.name.clone());
        }
    }

    let label = if label_parts.is_empty() {
        name.to_owned()
    } else {
        format!("{} {}", name, label_parts.join(" "))
    };

    let active_parameter = if parameters.is_empty() {
        0
    } else {
        let max_idx = u32::try_from(parameters.len() - 1).unwrap_or(0);
        active_param.min(max_idx)
    };

    SignatureHelp {
        signatures: vec![SignatureInformation {
            label,
            parameters,
            documentation: if doc.is_empty() {
                None
            } else {
                Some(doc.to_owned())
            },
        }],
        active_signature: 0,
        active_parameter,
    }
}
