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

//! Cards for user commands: procedures with their docstrings, ensemble subcommands and aliases.

use super::Hover;
use tcl_binding::declarations::ProcDef;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::positions::byte_offset_at;
use tcl_ide_names::call_resolution::{
    CallResolution, ensemble_called_procedure, invocation_head_at, namespace_context_at,
    offset_is_command_head, proc_declaration_at, renamed_procedure_called, resolve_called_proc,
    resolved_indirect_head_proc,
};
use tcl_ide_names::command_invocation::invocation_reference_at;
use tcl_ide_names::method_receivers::original_instance_method_at_cursor;
use tcl_ide_names::source_documentation::proc_hover_text;

/// `<ensemble> <subcommand>` hover — a static `namespace ensemble create
/// -map`/`-subcommands` mapping, the hover twin of
/// `definition()`'s identical check. Extracted from
/// [`super::hover_with_profile`] to stay within the line budget.
pub(super) fn ensemble_subcommand_hover(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    ctx: CallResolution<'_>,
) -> Option<Hover> {
    // Logical source inventories do not select static ensemble map entries.
    // The report-map target is unavailable as a substitute for that binding.
    if analysis.allows_retained_logical_declaration_advice() {
        return None;
    }
    let (head, sub, is_dollar) =
        original_instance_method_at_cursor(source, analysis, line, character)?;
    if is_dollar {
        return None;
    }
    let line_index = tcl_lexer::LineIndex::new(source);
    let cursor_offset = byte_offset_at(&line_index, source, line, character);
    let proc_def = ensemble_called_procedure(analysis, source, (&head, &sub), cursor_offset, ctx)?;
    let text = format!(
        "**Ensemble subcommand** of `{head}`\n\n{}",
        proc_hover_text(proc_def)
    );
    Some(Hover::markdown(text))
}

/// Proc hover at `cursor_offset`: namespace-aware, following C Tcl's
/// command resolution (`Tcl_FindCommand`, `tclNamesp.c`) — the cursor's
/// namespace first (consulting `analysis.namespace_overrides` ahead of the
/// ordinary lexical walk), then the global namespace.
/// Extracted from [`super::hover_with_profile`] to keep it within the line budget.
/// Gated on the cursor's word actually occupying the enclosing command's
/// head position: hover shares `definition()`'s text-scan fallback, so
/// without the gate an ordinary *argument* that happens to share a proc's
/// name renders that proc's documentation. See
/// [`offset_is_command_head`].
///
/// An already-resolved **indirect** head (a constant `${ns}::cmd` / `$cmd`)
/// is answered from the analyser's own resolution, since the
/// span carries no written command name for the bareword lookup to use.
pub(super) fn proc_hover_at(
    analysis: &AnalysisResult,
    source: &str,
    cursor_offset: u32,
    word: &str,
    ctx: CallResolution<'_>,
) -> Option<Hover> {
    if analysis.allows_retained_logical_declaration_advice() {
        let config = analysis.body_lexer_config?;
        let image = tcl_lexer::SourceImage::document(source);
        if !analysis.matches_original_source_image(&image, config) {
            return None;
        }
        if let Some(declarations) =
            analysis.checked_logical_source_procedure_declarations(&image, config)
        {
            let mut selected = declarations.into_iter().filter(|declaration| {
                let span = declaration.metadata().name_span;
                span.start() <= cursor_offset && cursor_offset < span.end()
            });
            if let Some(declaration) = selected.next() {
                return selected
                    .next()
                    .is_none()
                    .then(|| Hover::markdown(proc_hover_text(declaration.metadata())));
            }
        }
        let call = tcl_binding::registry_invocation::source_structure::source_logical_procedure_call_for_cursor(
            source,
            analysis,
            cursor_offset,
        )?;
        let declaration = call.declaration(analysis)?;
        return Some(Hover::markdown(format!(
            "**Possible procedure**\n\n{}",
            proc_hover_text(declaration.metadata())
        )));
    }
    // A proc's own declaration name (`proc greet …`) is an argument of
    // `proc`, so the head gate below would refuse it; it is answered here,
    // mirroring how `definition()` consults `proc_declaration_sites` before
    // its own call resolution.
    if let Some(proc_def) = proc_declaration_at(analysis, cursor_offset) {
        return Some(Hover::markdown(proc_hover_text(proc_def)));
    }
    if let Some(invocation) = invocation_reference_at(analysis, cursor_offset)
        && !invocation.lookup.is_execution_site()
    {
        let reference = invocation.resolved_command_reference.as_ref()?;
        let definition = reference
            .linked_definition()
            .or_else(|| reference.definition())?;
        let proc_def = analysis.proc_for_definition(definition, source)?;
        return Some(Hover::markdown(proc_hover_text(proc_def)));
    }
    if let Some(proc_def) = resolved_indirect_head_proc(analysis, cursor_offset) {
        return Some(Hover::markdown(proc_hover_text(proc_def)));
    }
    if !offset_is_command_head(analysis, cursor_offset) {
        return None;
    }
    if let Some(text) = renamed_procedure_text(analysis, source, cursor_offset, word, ctx) {
        return Some(Hover::markdown(text));
    }
    let namespace = namespace_context_at(
        &analysis.global_scope,
        cursor_offset,
        &analysis.namespace_overrides,
    );
    let proc_def = resolve_called_proc(analysis, source, &namespace, word, cursor_offset, ctx)?;
    Some(Hover::markdown(proc_hover_text(proc_def)))
}

/// The procedure the names alone resolve a command head to, through the
/// namespace, its path and its imports, as go-to-definition follows them.
fn named_procedure_text(
    analysis: &AnalysisResult,
    source: &str,
    cursor: u32,
    word: &str,
    ctx: CallResolution<'_>,
) -> Option<String> {
    if analysis.allows_lexical_declaration_advice() || analysis.command_is_proved_missing_at(cursor)
    {
        return None;
    }
    let view = analysis.for_name_advice();
    let namespace = namespace_context_at(&view.global_scope, cursor, &view.namespace_overrides);
    resolve_called_proc(&view, source, &namespace, word, cursor, ctx).map(proc_hover_text)
}

/// The procedure that a call reaches under the name a `rename` gave it, shown
/// under that name (#3070).
fn renamed_procedure_text(
    analysis: &AnalysisResult,
    source: &str,
    cursor: u32,
    word: &str,
    ctx: CallResolution<'_>,
) -> Option<String> {
    if !offset_is_command_head(analysis, cursor) || analysis.command_is_retired_at(source, cursor) {
        return None;
    }
    let namespace = namespace_context_at(
        &analysis.global_scope,
        cursor,
        &analysis.namespace_overrides,
    );
    let (qualified_name, procedure) =
        renamed_procedure_called(analysis, &namespace, word, cursor, ctx)?;
    Some(proc_hover_text(&ProcDef {
        qualified_name,
        ..procedure.clone()
    }))
}

/// Display answer for a command head nothing resolves: the procedure the
/// document declares under that simple name, smallest qualified name first so
/// the answer is stable. Reads the independently retained original
/// declarations, never a reporting map, and yields to a registry builtin.
pub(super) fn lenient_declared_procedure_hover(
    analysis: &AnalysisResult,
    source: &str,
    cursor_offset: u32,
    word: &str,
    ctx: CallResolution<'_>,
) -> Option<Hover> {
    if !offset_is_command_head(analysis, cursor_offset)
        || analysis.command_is_retired_at(source, cursor_offset)
    {
        return None;
    }
    if let Some(text) = renamed_procedure_text(analysis, source, cursor_offset, word, ctx)
        .or_else(|| named_procedure_text(analysis, source, cursor_offset, word, ctx))
    {
        return Some(Hover::markdown(text));
    }
    if tcl_syntax::naming::is_qualified(word.as_bytes())
        || ctx
            .registry
            .is_some_and(|registry| registry.get(word).is_some())
    {
        return None;
    }
    let procedure = analysis
        .original_procedure_declarations()
        .map(tcl_binding::signature_scan::original_name::SourceDeclarationMetadata::metadata)
        .filter(|procedure| {
            procedure.name == word
                && !tcl_registry::mathfunc::is_in_mathfunc_namespace(&procedure.qualified_name)
        })
        .min_by(|left, right| {
            left.qualified_name
                .cmp(&right.qualified_name)
                .then_with(|| left.name_span.start().cmp(&right.name_span.start()))
        })?;
    Some(Hover::markdown(format!(
        "**Possible procedure**\n\n{}",
        proc_hover_text(procedure)
    )))
}

/// Alias hover at a genuine command head. Original aliases require their
/// post-argv publication and implementation receipt; lexical-only profiles
/// retain a separate declaration-advice presentation path.
pub(super) fn alias_hover_at(
    source: &str,
    analysis: &AnalysisResult,
    cursor: u32,
    word: &str,
) -> std::ops::ControlFlow<Option<String>> {
    use std::ops::ControlFlow::{Break, Continue};
    use tcl_binding::command_binding::SourceCommandReferenceBinding;
    use tcl_names::command::BindingKind;
    let Some(invocation) = invocation_head_at(analysis, cursor) else {
        return Continue(());
    };
    let allow_legacy_alias_labels = analysis.allows_lexical_declaration_advice()
        && !analysis.allows_retained_logical_declaration_advice();
    let Some(reference) = invocation.resolved_command_reference.as_ref() else {
        if allow_legacy_alias_labels {
            return lexical_alias_hover_text(analysis, word)
                .map_or(Continue(()), |text| Break(Some(text)));
        }
        return Continue(());
    };
    if !matches!(
        reference.binding(),
        SourceCommandReferenceBinding::Direct {
            kind: BindingKind::Alias,
            ..
        } | SourceCommandReferenceBinding::Imported {
            kind: BindingKind::Alias,
            ..
        }
    ) {
        return Continue(());
    }
    let original = || {
        let lookup = invocation.original_lookup.as_ref()?;
        if lookup.site().source.source_image() != &tcl_lexer::SourceImage::document(source) {
            return None;
        }
        let realm = analysis.retained_command_realm()?;
        let binding = realm.invocation_at_source(&invocation.name, lookup.site().offset);
        let target = binding.original_alias_target_for_reference(reference)?;
        let mut rendered = Vec::with_capacity(target.arguments().len() + 1);
        for input in std::iter::once(target.name_input()).chain(target.arguments()) {
            if input.policy() != lookup.policy() {
                return None;
            }
            rendered.push(tcl_syntax::native_string::resident_name_label(
                input.bytes(),
            ));
        }
        Some(format!("**Alias** \u{2192} `{}`", rendered.join(" ")))
    };
    let answer = original();
    if answer.is_none() && allow_legacy_alias_labels {
        return Break(lexical_alias_hover_text(analysis, word));
    }
    Break(answer)
}

/// Explicitly bounded legacy declaration advice, without a native source name
/// policy. It never supplies a target for an original/native alias receipt.
fn lexical_alias_hover_text(analysis: &AnalysisResult, word: &str) -> Option<String> {
    if !analysis.allows_lexical_declaration_advice() {
        return None;
    }
    for alias in analysis
        .command_aliases
        .values()
        .filter(|alias| alias.source_name.is_none())
    {
        let simple = tcl_syntax::naming::unroot_rooted_key(&alias.qualified_name)
            .unwrap_or(&alias.qualified_name);
        if simple == word || alias.qualified_name == word {
            let mut target = alias.target.as_str().to_owned();
            if !alias.extras.is_empty() {
                target.push(' ');
                target.push_str(&alias.extras.join(" "));
            }
            return Some(format!("**Alias** \u{2192} `{target}`"));
        }
    }
    None
}
