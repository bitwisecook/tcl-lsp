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

//! Method rename by name, for a program whose member proof is incomplete.
//!
//! The proved plan (`original_member_rename`) needs every receiver and every
//! class of the override family closed. This one runs the name-based hazard
//! gate and family edits instead, and keeps the refusal when the method's name
//! is written anywhere those edits do not explain.

use std::collections::{HashMap, HashSet};

use tcl_ide_names::receiver_identity::{method_at_command, object_method_rename_at};

use super::advised::{refusal_code, whole_words};
use super::{
    AnalysisResult, Backend, DocumentSourceResult, DocumentState, Position, PrepareRenameResponse,
    TextEdit, Uri, WorkspaceEdit, core_rename, core_rename_safety, jsonrpc, lift_lsp_range,
    line_col_to_byte_offset, rename_refusal_error,
};

/// Codes with which the proved member plan says it could not see enough.
const COVERAGE_REFUSALS: [&str; 4] = [
    "unknown-current-source-member-roster",
    "unclosed-original-member-family",
    "incomplete-original-member-coverage",
    "unclosed-original-member-name-links",
];

pub(super) fn refused_for_member_coverage(refusal: &jsonrpc::Error) -> bool {
    refusal_code(refusal).is_some_and(|code| COVERAGE_REFUSALS.contains(&code))
}

/// Whether `source` writes `method` at a place that neither the edits nor a
/// record of some other symbol explains.
fn has_an_unexplained_word(
    source: &str,
    analysis: &AnalysisResult,
    method: &str,
    edited: &HashSet<u32>,
    others: &[tcl_lexer::Span],
) -> bool {
    let mut open: Vec<(usize, usize)> = whole_words(source, method)
        .filter(|&(start, _)| !u32::try_from(start).is_ok_and(|start| edited.contains(&start)))
        .collect();
    if open.is_empty() {
        return false;
    }
    let mut explain = |span: tcl_lexer::Span| {
        open.retain(|&(start, end)| {
            !(span.start() as usize <= start && end <= span.end() as usize)
        });
    };
    for other in others {
        explain(*other);
    }
    for class in analysis.all_classes.values() {
        explain(class.name_span);
        for method in class.methods.values().chain(class.class_methods.values()) {
            explain(method.name_span);
        }
    }
    for (_, span) in &analysis.proc_declaration_sites {
        explain(*span);
    }
    for invocation in &analysis.command_invocations {
        explain(invocation.range);
    }
    tcl_ide_model::executable_regions::visit_analysis_executable_commands(
        source,
        analysis,
        &mut |command, _, _| {
            if let Some(call) = method_at_command(analysis, source, command)
                && !edited.contains(&call.method().name_span.start())
            {
                explain(call.selector());
            }
            false
        },
    );
    !open.is_empty()
}

/// Where the cursor's method is declared, when `pos` is a word inside the
/// class body that only the method's name connects to it.
fn declaration_of_enclosing_member(
    doc: &DocumentState,
    view: &AnalysisResult,
    pos: Position,
) -> Option<Position> {
    let word = core_rename::original_word_prepare_at(&doc.text, pos.line, pos.character, view)?
        .placeholder;
    let cursor = line_col_to_byte_offset(&doc.text, pos.line, pos.character)
        .and_then(|offset| u32::try_from(offset).ok())?;
    let (class, method, is_classmethod) =
        core_rename::untargeted_member_rename_target(view, &word, cursor)?;
    let class = view.all_classes.get(&class)?;
    let members = if is_classmethod {
        &class.class_methods
    } else {
        &class.methods
    };
    let range = tcl_ide_model::positions::span_to_range(
        &doc.text,
        &doc.line_index,
        members.get(&method)?.name_span,
    );
    Some(lift_lsp_range(range).start)
}

impl Backend {
    /// The method rename the names support, a refusal that says which call is
    /// in the way, or `None` to keep the proved plan's refusal.
    pub(super) async fn advised_method_rename(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        pos: Position,
        new_name: &str,
    ) -> DocumentSourceResult<Option<jsonrpc::Result<WorkspaceEdit>>> {
        let view = analysis.for_name_advice();
        if let Some(edit) = self
            .advised_object_method_rename(uri, doc, &view, pos, new_name)
            .await?
        {
            return Ok(Some(edit));
        }
        let mut pos = pos;
        let mut target = self
            .resolve_method_rename_target(uri, doc, &view, pos)
            .await?;
        if target.is_none()
            && let Some(declaration) = declaration_of_enclosing_member(doc, &view, pos)
        {
            pos = declaration;
            target = self
                .resolve_method_rename_target(uri, doc, &view, pos)
                .await?;
        }
        let Some((_, method, _)) = target else {
            return Ok(None);
        };
        if let Some(refusal) = self
            .method_rename_refusal(uri, doc, &view, pos, new_name)
            .await?
        {
            return Ok(Some(Err(rename_refusal_error(&refusal))));
        }
        let Some(changes) = self
            .method_family_rename_tier(uri, doc, &view, pos, new_name)
            .await?
        else {
            return Ok(None);
        };
        Ok(self
            .edits_explain_every_word(uri, &method, &changes, &[])
            .await?
            .then_some(Ok(WorkspaceEdit {
                changes: Some(changes),
                document_changes: None,
                change_annotations: None,
            })))
    }

    /// The rename of a method installed on one object or why it is refused,
    /// and `None` when the cursor names no such method.
    async fn advised_object_method_rename(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        view: &AnalysisResult,
        pos: Position,
        new_name: &str,
    ) -> DocumentSourceResult<Option<jsonrpc::Result<WorkspaceEdit>>> {
        let refuse = |reason: String| {
            Ok(Some(Err(rename_refusal_error(
                &core_rename_safety::RenameRefusal {
                    reason: format!("cannot rename to `{new_name}`: {reason}"),
                    range: None,
                },
            ))))
        };
        let planned = line_col_to_byte_offset(&doc.text, pos.line, pos.character)
            .and_then(|offset| u32::try_from(offset).ok())
            .and_then(|cursor| object_method_rename_at(view, &doc.text, cursor, new_name));
        let rename = match planned {
            None => return Ok(None),
            Some(Ok(rename)) => rename,
            Some(Err(reason)) => return refuse(reason),
        };
        if !core_rename::is_safe_symbol_name(new_name) {
            return refuse("it is not a name every call can write".to_owned());
        }
        let mut edits = Vec::new();
        super::merge_span_edits(
            &mut edits,
            rename.sites,
            &doc.line_index,
            &doc.text,
            new_name,
        );
        let changes = HashMap::from([(uri.clone(), edits)]);
        if !self
            .edits_explain_every_word(uri, &rename.name, &changes, &rename.others)
            .await?
        {
            return refuse(format!(
                "some mention of `{}` cannot be matched to an object",
                rename.name
            ));
        }
        Ok(Some(Ok(WorkspaceEdit {
            changes: Some(changes),
            document_changes: None,
            change_annotations: None,
        })))
    }

    async fn edits_explain_every_word(
        &self,
        uri: &Uri,
        method: &str,
        changes: &HashMap<Uri, Vec<TextEdit>>,
        others: &[tcl_lexer::Span],
    ) -> DocumentSourceResult<bool> {
        let documents = self.original_declaration_documents(uri).await?;
        for (owner, source, analysis) in &documents {
            let edited: HashSet<u32> = changes
                .iter()
                .filter(|(changed, _)| changed.as_str() == owner)
                .flat_map(|(_, edits)| edits)
                .filter_map(|edit| {
                    line_col_to_byte_offset(
                        source,
                        edit.range.start.line,
                        edit.range.start.character,
                    )
                })
                .filter_map(|offset| u32::try_from(offset).ok())
                .collect();
            let others = if owner == uri.as_str() { others } else { &[] };
            let view = analysis.for_name_advice();
            if has_an_unexplained_word(source, &view, method, &edited, others) {
                return Ok(false);
            }
        }
        // An edit in a document this census does not hold cannot be checked.
        Ok(changes.keys().all(|changed| {
            documents
                .iter()
                .any(|(owner, _, _)| owner == changed.as_str())
        }))
    }

    /// The method word at `pos`, when the names identify its method.
    pub(super) async fn advised_method_prepare(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        pos: Position,
    ) -> DocumentSourceResult<Option<PrepareRenameResponse>> {
        let view = analysis.for_name_advice();
        if self
            .resolve_method_rename_target(uri, doc, &view, pos)
            .await?
            .is_none()
        {
            return Ok(None);
        }
        Ok(core_rename::prepare_rename_in_program(
            &doc.text,
            pos.line,
            pos.character,
            &view,
            tcl_ide_names::call_resolution::CallResolution::document_only(),
        )
        .map(|word| PrepareRenameResponse::RangeWithPlaceholder {
            range: lift_lsp_range(word.range),
            placeholder: word.placeholder,
        }))
    }
}
