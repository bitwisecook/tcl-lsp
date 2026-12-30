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

//! Hover documentation from retained original declaration and source schemas.

use super::Hover;
use std::fmt::Write;
use std::ops::ControlFlow;
use tcl_binding::registry_invocation::source_structure::{
    OriginalRegistrySource, OriginalRegistryWords,
};
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::source_structure;
use tcl_ide_names::call_resolution::{
    CallResolution, import_chain_target, namespace_context_at, offset_is_command_head,
};
use tcl_ide_names::declarations::select_at_offset;
use tcl_lexer::{NativeWord, SourceImage, Span};
use tcl_registry::model::ResolvedContext;
use tcl_registry::{CommandSpec, ResolvedInvocation, SubCommand};

/// A positively retained conditional Registry schema may document an operand
/// even when an unknown command world cannot select an object method. This
/// does not turn the unavailable method query into a runtime selection.
pub(super) fn conditional_hover(
    source: &str,
    analysis: &AnalysisResult,
    cursor: u32,
) -> Option<Hover> {
    let structure = source_structure::SourceStructure::capture(
        source,
        Some(analysis),
        analysis.body_lexer_config?,
    )?;
    let command = structure
        .commands()
        .iter()
        .filter(|command| contains(command.span, cursor))
        .min_by_key(|command| command.span.end() - command.span.start())?;
    let words = tcl_binding::registry_invocation::source_structure::source_registry_words(
        source, analysis, command,
    )?;
    matches!(words.source(), OriginalRegistrySource::Conditional(_)).then_some(())?;
    schema_hover(analysis, &words, cursor).map(Hover::markdown)
}

/// Schema documentation only; declarations, aliases and runtime lookup stay
/// with their independently selected owners.
pub(super) fn schema_only_hover(
    source: &str,
    analysis: &AnalysisResult,
    cursor: u32,
) -> Option<Hover> {
    let command = documentation_command(source, analysis, cursor)?;
    let words = tcl_binding::registry_invocation::source_structure::source_registry_words(
        source, analysis, &command,
    )?;
    schema_hover(analysis, &words, cursor).map(Hover::markdown)
}

pub(super) fn region_owns_documentation_cursor(
    source: &str,
    analysis: &AnalysisResult,
    cursor: u32,
    region: &tcl_binding::command_binding::OriginalSourceConditionalRegion,
) -> Option<bool> {
    region.matches_region_analysis(analysis).then_some(())?;
    let command = documentation_command(source, analysis, cursor)?;
    Some(region.owns_original_command_at(analysis, command.span.start()))
}

fn documentation_command(
    source: &str,
    analysis: &AnalysisResult,
    cursor: u32,
) -> Option<tcl_source::segment::SegmentedCommand> {
    let structure = source_structure::SourceStructure::capture(
        source,
        Some(analysis),
        analysis.body_lexer_config?,
    )?;
    structure
        .into_commands()
        .into_iter()
        .filter(|command| contains(command.span, cursor))
        .min_by_key(|command| command.span.end() - command.span.start())
}

pub(super) fn hover(source: &str, analysis: &AnalysisResult, cursor: u32) -> Option<Hover> {
    // naming.core.original-registry-source-hover
    // docs/design/analysis/name-resolution-proofs/original-registry-source-hover.md
    if let Some(text) = declaration_hover(source, analysis, cursor) {
        return Some(Hover::markdown(text));
    }
    if let Some(text) = member_keyword_hover(source, analysis, cursor) {
        return Some(Hover::markdown(text));
    }
    if let Some(text) = selected_definition_scoped_hover(source, analysis, cursor) {
        return Some(Hover::markdown(text));
    }
    let config = analysis.body_lexer_config?;
    let structure = source_structure::SourceStructure::capture(source, Some(analysis), config)?;
    let command = structure
        .commands()
        .iter()
        .filter(|command| contains(command.span, cursor))
        .min_by_key(|command| command.span.end() - command.span.start())?;
    if let Some(text) = scoped_hover(source, analysis, command.span.start(), cursor) {
        return Some(Hover::markdown(text));
    }
    if let ControlFlow::Break(answer) = method_context_hover(source, analysis, cursor) {
        return answer;
    }
    let parent = structure.definition_parent_of(command.span);
    let Some(words) = tcl_binding::registry_invocation::source_structure::source_registry_words(
        source, analysis, command,
    )
    .or_else(|| {
        tcl_binding::registry_invocation::source_structure::source_registry_words_in_definition_body(
            source, analysis, command, parent?,
        )
    }) else {
        return document_member_row_hover(analysis, command, parent?, cursor).map(Hover::markdown);
    };
    if let Some(head) = words.head_source()
        && contains(head.span(), cursor)
        && let Some(word) = head.word()
        && let Ok(name) = word.try_text()
        && let ControlFlow::Break(answer) = super::alias_hover_at(source, analysis, cursor, name)
    {
        return answer.map(Hover::markdown);
    }
    let text = schema_hover(analysis, &words, cursor)?;
    Some(Hover::markdown(text))
}

/// A declaration document's own non-block member row (a `SpecTcl` property
/// inside `command { ... }`) documented from the document registry's
/// descriptor for that keyword. Display only: the member grammar of the
/// retained parent selects the keyword; no runtime command is selected.
fn document_member_row_hover(
    analysis: &AnalysisResult,
    command: &tcl_source::segment::SegmentedCommand,
    parent: &tcl_binding::registry_invocation::OriginalSourceScriptBody,
    cursor: u32,
) -> Option<String> {
    let context = analysis.resolved_input.as_ref()?.context_registry();
    let registry = context.commands();
    let document = registry.document_grammar()?;
    let grammar = parent
        .source_words()
        .with_source_schema(&context, |schema| {
            schema.authored_source_definition_body_grammar()
        })
        .flatten()?;
    (grammar.family == document.family).then_some(())?;
    let members = parent.definition_member_region(&context, parent.content_span())?;
    let words = members.original_command_words_at(command.argv.first()?.span.start())?;
    contains(words.first()?.span(), cursor).then_some(())?;
    let member = members.member_keyword(words)?;
    let spec = registry.get(member.keyword)?;
    let mut text = command_text(spec, context.context(), None);
    text.push_str("\n\n_Closed document member documentation from its original parent; no runtime command availability follows._");
    Some(text)
}

/// Documentation from the exact selected source definition member. This is
/// scoped authoring vocabulary only, not a runtime command selection.
fn selected_definition_scoped_hover(
    source: &str,
    analysis: &AnalysisResult,
    cursor: u32,
) -> Option<String> {
    let selection =
        source_structure::SourceStructure::definition_grammar_at(source, analysis, cursor);
    let (environment, selected) = selection.selected_scoped_head(source, analysis, cursor)?;
    let mut out = format!("**`{}`** — {} command\n", selected.name, environment.name);
    if let Some(hover) = &selected.hover {
        if !hover.summary.is_empty() {
            let _ = write!(out, "\n{}\n", hover.summary);
        }
        if !hover.snippet.is_empty() {
            let _ = write!(out, "\n```tcl\n{}\n```\n", hover.snippet);
        }
    } else if !selected.detail.is_empty() {
        let _ = write!(out, "\n{}\n", selected.detail);
    }
    out.push_str("\n\n_Source vocabulary for this body._");
    Some(out)
}

/// Procedure or class declaration card for the original declaration whose
/// name covers `cursor`.
fn declaration_hover(source: &str, analysis: &AnalysisResult, cursor: u32) -> Option<String> {
    let ControlFlow::Break(Some(identity)) =
        select_at_offset("hover://document", source, analysis, cursor)
    else {
        return None;
    };
    if let Some(declaration) = identity.procedure_metadata(analysis) {
        return Some(super::proc_hover_text(declaration.metadata()));
    }
    identity
        .class_metadata(analysis)
        .map(|declaration| super::class_hover_text(analysis, declaration.metadata()))
}

/// A `constructor` / `destructor` keyword written inside an original class
/// body hovers as the member that keyword declares on that class. This is
/// source documentation from the class's own retained declaration; it claims
/// no callable command of that name.
fn member_keyword_hover(source: &str, analysis: &AnalysisResult, cursor: u32) -> Option<String> {
    let config = analysis.body_lexer_config?;
    let image = SourceImage::document(source);
    if !analysis.matches_original_source_image(&image, config) {
        return None;
    }
    let word = source_structure::original_complete_cursor_word(source, analysis, cursor)
        .and_then(|word| word.static_unicode_value())?;
    // registry-axis-ok: definition_body — TclOO lifecycle member keywords; until the definition-body grammar exposes lifecycle members
    if word != "constructor" && word != "destructor" {
        return None;
    }
    let class = analysis
        .original_class_declarations()
        .map(tcl_binding::signature_scan::original_name::SourceDeclarationMetadata::metadata)
        .filter(|class| class.body_span.start() < cursor && cursor < class.body_span.end())
        .min_by_key(|class| class.body_span.end() - class.body_span.start())?;
    let qname = &class.qualified_name;
    // registry-axis-ok: definition_body — TclOO lifecycle member keywords; until the definition-body grammar exposes lifecycle members
    if word == "constructor" {
        let ctor = class
            .constructors
            .first()
            .filter(|ctor| ctor.is_declared_by_keyword(&word))?;
        return Some(format!(
            "**{}** of `{qname}` ({} param(s)){}",
            ctor.kind,
            ctor.params.len(),
            tcl_ide_names::source_documentation::member_declaration_text(
                &word,
                ctor,
                (source, analysis),
            ),
        ));
    }
    let dtor = class
        .destructor
        .as_ref()
        .filter(|dtor| dtor.is_declared_by_keyword(&word))?;
    Some(format!("**{}** of `{qname}`", dtor.kind))
}

fn contains(span: Span, cursor: u32) -> bool {
    span.start() <= cursor && cursor < span.end()
}

fn schema_hover(
    analysis: &AnalysisResult,
    words: &OriginalRegistryWords,
    cursor: u32,
) -> Option<String> {
    let context = analysis.resolved_input.as_ref()?.context_registry();
    let head = words
        .head_source()
        .is_some_and(|head| contains(head.span(), cursor));
    let mut operands = words
        .operands()
        .iter()
        .enumerate()
        .filter_map(|(ordinal, operand)| {
            contains(operand.as_ref()?.span(), cursor).then_some(ordinal)
        });
    let argument = operands.next();
    if operands.next().is_some() {
        return None;
    }
    let mut text = words
        .with_source_schema(&context, |schema| {
            let spec = schema.authored_source_descriptors().command;
            if head {
                return Some(command_text(
                    spec,
                    context.context(),
                    schema.semantics.options.availability.package_version,
                ));
            }
            operand_text(schema, spec, context.context(), argument?)
        })
        .flatten()?;
    match words.source() {
        OriginalRegistrySource::Selected => {}
        OriginalRegistrySource::ConditionalNativeSource(_) => return None,
        OriginalRegistrySource::DefinitionMember(_) => {
            text.push_str("\n\n_Closed document member documentation from its original parent; no runtime command availability follows._");
        }
        OriginalRegistrySource::Scoped(_) => {
            text.push_str("\n\n_Scoped source documentation from the retained original body; runtime command availability is unresolved._");
        }
        OriginalRegistrySource::SourceTransitions(_) => {
            text.push_str(
                "\n\n_Source transition documentation; command availability is unresolved._",
            );
        }
        OriginalRegistrySource::ProducedPrefix(_) => {
            text.push_str("\n\n_Produced prefix source documentation; future command availability is unresolved._");
        }
        OriginalRegistrySource::Conditional(_) => {
            text.push_str("\n\n_Source documentation; command availability is unresolved._");
        }
        OriginalRegistrySource::Vendor(_) => {
            text.push_str("\n\n_Hosted source documentation; command availability is unresolved._");
        }
    }
    Some(text)
}

/// A bare `my`, `self` or `link` head: its card where the frame gives it the
/// command, and nothing elsewhere.
fn method_context_hover(
    source: &str,
    analysis: &AnalysisResult,
    cursor: u32,
) -> ControlFlow<Option<Hover>> {
    let selected = offset_is_command_head(analysis, cursor)
        .then(|| {
            let word = source_structure::original_complete_cursor_word(source, analysis, cursor)?
                .static_unicode_value()?;
            let context = analysis.resolved_input.as_ref()?.context_registry();
            let spec = context
                .context()
                .resolve_spec(context.commands().facts(), &word)?;
            (spec
                .traits
                .contains(tcl_registry::Traits::TCLOO_METHOD_CONTEXT)
                && !analysis
                    .all_procs
                    .keys()
                    .any(|name| tcl_syntax::naming::key_tail(name) == word))
            .then_some((spec, context))
        })
        .flatten();
    let Some((spec, context)) = selected else {
        return ControlFlow::Continue(());
    };
    let frame = tcl_ide_names::oo_dispatch::OoFrame::at(analysis, cursor);
    ControlFlow::Break(
        frame
            .admits_selected_spec(spec)
            .then(|| Hover::markdown(command_text(spec, context.context(), None))),
    )
}

/// A command head that names a package's command through `namespace import`.
pub(super) fn imported_command_hover(
    analysis: &AnalysisResult,
    ctx: CallResolution<'_>,
    cursor: u32,
    word: &str,
) -> Option<Hover> {
    if !offset_is_command_head(analysis, cursor) {
        return None;
    }
    let named;
    let view = if analysis.allows_lexical_declaration_advice() {
        analysis
    } else {
        named = analysis.for_name_advice();
        &named
    };
    let namespace = namespace_context_at(&view.global_scope, cursor, &view.namespace_overrides);
    // The imports are recorded against the start of the calling word.
    let call = view
        .command_invocations
        .iter()
        .find(|call| contains(call.range, cursor))?;
    let source = import_chain_target(view, ctx, &namespace, word, call.range.start())?;
    let qualified = tcl_syntax::naming::qualify(&source, word);
    let context = analysis.resolved_input.as_ref()?.context_registry();
    let spec = context.context().resolve_spec(
        context.commands().facts(),
        tcl_syntax::naming::without_leading_colons(&qualified),
    )?;
    Some(Hover::markdown(command_text(spec, context.context(), None)))
}

/// The invocation a descriptor with no authored hover still states: its first
/// form, else one word for each argument its arity admits.
fn declared_synopsis(spec: &CommandSpec) -> String {
    if let Some(form) = spec.forms.iter().find(|form| !form.synopsis.is_empty()) {
        return form.synopsis.to_owned();
    }
    let mut out = spec.name.to_owned();
    for _ in 0..spec.arity.min {
        out.push_str(" arg");
    }
    if spec.arity.is_unlimited() {
        out.push_str(" ?arg ...?");
    } else {
        for _ in spec.arity.min..spec.arity.max {
            out.push_str(" ?arg?");
        }
    }
    out
}

fn command_text(
    spec: &CommandSpec,
    context: &ResolvedContext,
    package_version: Option<&str>,
) -> String {
    let hover = spec.hover.as_ref();
    // A descriptor with no declared provider package is part of the selected
    // dialect's own command set, so it is labelled a built-in command, as on
    // the original registry hover. A packaged descriptor names its provider
    // below instead. The label is source documentation, not a runtime
    // availability claim (see the italic notes `schema_hover` appends).
    let label = if hover.is_some() && spec.required_package.is_none() {
        "built-in command"
    } else {
        "command documentation"
    };
    let mut out = format!("**`{}`** — {label}\n", spec.name);
    if let Some(hover) = hover {
        if !hover.summary.is_empty() {
            let _ = write!(out, "\n{}\n", hover.summary);
        }
        if let Some(synopsis) = hover.synopsis.first() {
            let _ = write!(out, "\n```tcl\n{synopsis}\n```\n");
        }
    } else {
        let _ = write!(out, "\n```tcl\n{}\n```\n", declared_synopsis(spec));
    }
    let mut names = context
        .available_subcommands(spec)
        .into_iter()
        .filter(|sub| sub.available_for_version(package_version))
        .map(|sub| sub.name)
        .collect::<Vec<_>>();
    if !names.is_empty() {
        names.sort_unstable();
        names.dedup();
        let _ = write!(out, "\nSubcommands: {}\n", names.join(", "));
    }
    if let Some(package) = spec.required_package {
        let _ = write!(out, "\nDeclared provider: `{package}`.\n");
        let _ = write!(
            out,
            "\n**Declared prerequisite**: `package require {package}`. Whether this prerequisite is already supplied at runtime is unresolved.\n"
        );
    }
    super::append_command_event_metadata(&mut out, spec, super::EventRelease::of(context));
    out
}

fn operand_text(
    schema: &ResolvedInvocation<'_, '_>,
    spec: &CommandSpec,
    context: &ResolvedContext,
    argument: usize,
) -> Option<String> {
    let sub = schema.authored_source_descriptors().subcommand;
    if argument == 0
        && let Some(sub) = sub
    {
        return Some(subcommand_text(spec.name, sub));
    }
    if argument == 1
        && let Some(sub) = sub.filter(|sub| !sub.sub_subcommands.is_empty())
    {
        let word = schema.words.arguments().literal_at(argument)?;
        let availability = schema.semantics.options.availability;
        let operation = sub.resolve_sub_subcommand_gated(
            word,
            availability.query,
            availability.package_version,
        )?;
        if !context.sub_subcommand_available(spec, sub, operation, availability.package_version) {
            return None;
        }
        let mut out = format!(
            "**`{} {} {}`** — subcommand\n",
            spec.name, sub.name, operation.name
        );
        if !operation.detail.is_empty() {
            let _ = write!(out, "\n{}\n", operation.detail);
        }
        if !operation.synopsis.is_empty() {
            let _ = write!(out, "\n```tcl\n{}\n```\n", operation.synopsis);
        }
        return Some(out);
    }
    option_text(schema, spec, argument)
}

fn subcommand_text(head: &str, sub: &SubCommand) -> String {
    subcommand_card(head, sub, "subcommand")
}

fn subcommand_card(head: &str, sub: &SubCommand, label: &str) -> String {
    let mut out = format!("**`{head} {}`** — {label}\n", sub.name);
    if let Some(hover) = &sub.hover {
        if !hover.summary.is_empty() {
            let _ = write!(out, "\n{}\n", hover.summary);
        }
        if let Some(synopsis) = hover.synopsis.first() {
            let _ = write!(out, "\n```tcl\n{synopsis}\n```\n");
        }
    } else {
        if !sub.detail.is_empty() {
            let _ = write!(out, "\n{}\n", sub.detail);
        }
        if !sub.synopsis.is_empty() {
            let _ = write!(out, "\n```tcl\n{}\n```\n", sub.synopsis);
        }
    }
    out
}

fn option_text(
    schema: &ResolvedInvocation<'_, '_>,
    spec: &CommandSpec,
    argument: usize,
) -> Option<String> {
    // naming.core.original-registry-source-hover
    // docs/design/analysis/name-resolution-proofs/original-registry-source-hover.md
    let scan = schema.authored_source_diagnostic_options()?;
    let selected = scan
        .options
        .iter()
        .find(|option| option.argument == argument)?;
    let option = selected.option;
    let owner = std::iter::once(spec.name)
        .chain(scan.subcommands.iter().copied())
        .collect::<Vec<_>>()
        .join(" ");
    let mut out = format!("**`{}`** — option of `{owner}`\n", option.name);
    if !option.detail.is_empty() {
        let _ = write!(out, "\n{}\n", option.detail);
    }
    if option.takes_value() && !option.value_hint().is_empty() {
        let _ = write!(out, "\nTakes a `{}` value.\n", option.value_hint());
    }
    if option.value_is_boolean() {
        let vocabulary = tcl_registry::abbrev::BOOLEAN_KEYWORDS
            .iter()
            .map(|word| format!("`{word}`"))
            .collect::<Vec<_>>()
            .join(", ");
        let _ = write!(out, "\nAccepts any boolean spelling: {vocabulary}.\n");
    }
    if !selected.available {
        out.push_str("\n_Not available in the active dialect._\n");
    }
    Some(out)
}

fn scoped_hover(
    source: &str,
    analysis: &AnalysisResult,
    command: u32,
    cursor: u32,
) -> Option<String> {
    let config = analysis.body_lexer_config?;
    let image = SourceImage::document(source);
    let body = tcl_binding::registry_invocation::original_scoped_body_in_source(
        analysis, &image, config, cursor,
    )?;
    let plan = tcl_lexer::native_script_words_in(image, body.content_span(), config).ok()?;
    let words = &plan
        .commands
        .iter()
        .find(|row| {
            row.words
                .first()
                .is_some_and(|head| head.span().start() == command)
        })?
        .words;
    let head = words.first()?;
    let selected = body.environment().command(&static_ascii_word(head)?)?;
    let mut out = if contains(head.span(), cursor) {
        let mut out = format!(
            "**`{}`** — {} command\n",
            selected.name,
            body.environment().name
        );
        if let Some(hover) = &selected.hover {
            if !hover.summary.is_empty() {
                let _ = write!(out, "\n{}\n", hover.summary);
            }
            if !hover.snippet.is_empty() {
                let _ = write!(out, "\n```tcl\n{}\n```\n", hover.snippet);
            }
        } else if !selected.detail.is_empty() {
            let _ = write!(out, "\n{}\n", selected.detail);
        }
        out
    } else {
        let word = words.get(1)?;
        if !contains(word.span(), cursor) {
            return None;
        }
        let sub = selected.subcommand(&static_ascii_word(word)?)?;
        scoped_operation_text(selected.name, body.environment().name, sub)
    };
    out.push_str("\n\n_Source vocabulary for this body._");
    Some(out)
}

/// A scoped-body operation (`top set` inside a `report::defstyle` body):
/// the same card as [`subcommand_text`], framed as an operation of the
/// scoped environment that declares it.
fn scoped_operation_text(head: &str, environment: &str, sub: &SubCommand) -> String {
    subcommand_card(head, sub, &format!("{environment} operation"))
}

fn static_ascii_word(word: &NativeWord) -> Option<String> {
    String::from_utf8(tcl_syntax::word_rules::original_static_word_ascii_presentation(word)?).ok()
}
