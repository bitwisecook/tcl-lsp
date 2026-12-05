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

//! Workspace source candidates retain the declaring bytes and the consumer's
//! independently selected source protocol. These suggestions grant no live
//! command existence, visibility, successful dispatch or edit capability.

use super::{CompletionItem, CompletionKind};
use tcl_binding::signature_scan::scope::SignatureSourceNameInput;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_workspace::workspace_index::WorkspaceIndex;
use tcl_lexer::SourceImage;

pub(super) fn items(
    source: &str,
    cursor: u32,
    analysis: &AnalysisResult,
    workspace: &WorkspaceIndex,
    partial: &str,
) -> Vec<CompletionItem> {
    let Some(config) = analysis.body_lexer_config else {
        return Vec::new();
    };
    let image = SourceImage::document(source);
    if !analysis.matches_original_source_image(&image, config) {
        return Vec::new();
    }
    if analysis.allows_lexical_declaration_advice() {
        return logical_workspace_items(analysis, workspace, config, partial);
    }
    // A hosted producer remains a separate purpose, including when its units
    // are unavailable. It cannot acquire a C or Jim protocol from a sibling.
    if analysis.has_original_vendor_source_names() {
        return vendor_items(source, cursor, analysis, workspace, partial);
    }
    let mut policy = None;
    for invocation in &analysis.command_invocations {
        if invocation.range.start() > cursor
            || invocation.range.end() < cursor
            || invocation.callback_arity.is_some()
            || invocation.is_mathfunc_call
        {
            continue;
        }
        let Some(input @ SignatureSourceNameInput::OriginalWord(_)) =
            invocation.original_name_input.as_ref()
        else {
            return Vec::new();
        };
        if !tcl_ide_names::original_name_edit::original_input_matches_source(
            source,
            analysis,
            input,
            invocation.range,
        ) {
            return Vec::new();
        }
        if policy
            .replace(input.policy())
            .is_some_and(|previous| previous != input.policy())
        {
            return Vec::new();
        }
    }
    let Some(policy) = policy else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for (uri, declaration, slot, selected_policy) in
        workspace.original_procedure_source_candidates()
    {
        let input = declaration.name_input();
        let Some(context) = workspace.diagnostic_source_context(uri) else {
            continue;
        };
        if selected_policy != policy
            || input.policy() != policy
            || input.source_image() != context.image()
            || input.lexer_config() != context.config()
        {
            continue;
        }
        // Avoid repeating an identical local insertion candidate. Distinct
        // counted slots and independent foreign declarations stay separate.
        if analysis
            .original_procedure_declarations()
            .any(|local| local == declaration)
        {
            continue;
        }
        let Some(spelling) = tcl_syntax::naming::native_command_source_word(
            policy.recipe(),
            slot,
            image.channel(),
            config,
        ) else {
            continue;
        };
        let metadata = declaration.metadata();
        // Labels display the counted slot; only the separately checked source
        // word above can be inserted into a command.
        let label = tcl_syntax::native_string::resident_name_label(slot.simple.as_bytes());
        if !label.starts_with(partial) && !spelling.starts_with(partial) {
            continue;
        }
        items.push(CompletionItem {
            label: label.clone(),
            insert_text: spelling,
            kind: CompletionKind::Function,
            detail: Some(format!(
                "Source declaration: {} (workspace: {uri})",
                super::proc_signature_str(metadata)
            )),
            sort_text: Some(format!("C0_{label}")),
            ..CompletionItem::default()
        });
    }
    items.sort_by(|left, right| {
        left.insert_text
            .cmp(&right.insert_text)
            .then_with(|| left.detail.cmp(&right.detail))
    });
    items
}

fn logical_workspace_items(
    analysis: &AnalysisResult,
    workspace: &WorkspaceIndex,
    config: tcl_lexer::LexerConfig,
    partial: &str,
) -> Vec<CompletionItem> {
    if !workspace.allows_lexical_rename_advice() {
        return Vec::new();
    }
    let mut items = Vec::new();
    for (_, declaration) in workspace.logical_procedure_source_candidates() {
        let Some(name) = declaration.name() else {
            continue;
        };
        let Some(spelling) = declaration.source_word(config) else {
            continue;
        };
        if (!name.starts_with(partial) && !spelling.starts_with(partial))
            || analysis.all_procs.values().any(|local| {
                analysis
                    .logical_source_procedure_declaration(local)
                    .and_then(|local| local.source_word(config))
                    .as_deref()
                    == Some(spelling.as_str())
            })
        {
            continue;
        }
        items.push(CompletionItem {
            label: name.to_owned(),
            insert_text: spelling,
            kind: CompletionKind::Function,
            detail: Some(format!(
                "{} params (workspace)",
                declaration.metadata().params.len()
            )),
            sort_text: Some(format!("C0_{name}")),
            ..CompletionItem::default()
        });
    }
    items.sort_by(|left, right| left.insert_text.cmp(&right.insert_text));
    items.dedup_by(|left, right| {
        left.insert_text == right.insert_text && left.detail == right.detail
    });
    items
}

fn vendor_items(
    source: &str,
    cursor: u32,
    analysis: &AnalysisResult,
    workspace: &WorkspaceIndex,
    partial: &str,
) -> Vec<CompletionItem> {
    let Some(config) = analysis.body_lexer_config else {
        return Vec::new();
    };
    let image = SourceImage::document(source);
    let mut policy = None;
    for occurrence in analysis.original_vendor_source_names() {
        let input = occurrence.name_input();
        if input.span().start() > cursor || input.span().end() < cursor {
            continue;
        }
        if occurrence.original_words().first() != Some(input.original_word()) {
            continue;
        }
        if !input.matches_source(&image, config)
            || input
                .literal_units(tcl_syntax::naming::VendorSourceNamePurpose::CommandHead)
                .is_none()
            || policy
                .replace(input.policy())
                .is_some_and(|previous| previous != input.policy())
        {
            return Vec::new();
        }
    }
    let Some(policy) = policy else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for (uri, context, record) in workspace.original_vendor_declarations() {
        let card = record.declaration();
        let Some(metadata) = card.procedure_metadata() else {
            continue;
        };
        let input = card.input();
        if input.policy() != policy || !input.matches_source(context.image(), context.config()) {
            continue;
        }
        if analysis
            .original_vendor_procedure_declarations()
            .any(|local| local.name_input() == input && local.metadata() == metadata)
        {
            continue;
        }
        let Some(spelling) =
            tcl_ide_names::vendor_declaration::source_word(input, card.purpose(), config)
        else {
            continue;
        };
        let Some(label) = tcl_ide_names::vendor_declaration::source_label(input, card.purpose())
        else {
            continue;
        };
        if !label.starts_with(partial) && !spelling.starts_with(partial) {
            continue;
        }
        items.push(CompletionItem {
            label: label.clone(),
            insert_text: spelling,
            kind: CompletionKind::Function,
            detail: Some(format!(
                "Hosted source declaration: {} (workspace: {uri})",
                super::proc_signature_str(metadata)
            )),
            sort_text: Some(format!("C0_{label}")),
            ..CompletionItem::default()
        });
    }
    items.sort_by(|left, right| {
        left.insert_text
            .cmp(&right.insert_text)
            .then_with(|| left.detail.cmp(&right.detail))
    });
    items
}
