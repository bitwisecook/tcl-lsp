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

//! The rename and prepare-rename request handlers.

use super::advised_methods::refused_for_member_coverage;
use super::{core_rename_safety, rename_refusal_error};
use crate::{
    Backend, ControlFlow, PrepareRenameResponse, RenameParams, TextDocumentPositionParams,
    WorkspaceEdit, core_rename, jsonrpc, lift_lsp_range, line_col_to_byte_offset,
    readonly_reference_reports,
};
use tower_lsp_server::ls_types::{Position, Range, TextDocumentIdentifier, WorkDoneProgressParams};

impl Backend {
    pub(crate) async fn serve_prepare_rename(
        &self,
        params: TextDocumentPositionParams,
    ) -> jsonrpc::Result<Option<PrepareRenameResponse>> {
        let conditional_uri = params.text_document.uri.clone();
        let conditional_uri_generation = self.live_publication_uri_generation(&conditional_uri);
        if !self
            .feature_enabled("rename", &params.text_document.uri)
            .await
        {
            return Ok(None);
        }
        let uri = params.text_document.uri.clone();
        let Some(doc) = self.read_document(&uri).await? else {
            return Ok(None);
        };
        let pos = tcl_lsp_session::positions::symbol_position(&doc.text, params.position);
        let analysis = self
            .analysis_for(&uri, doc.text.clone(), doc.dialect.clone())
            .await?;
        let refusal_error = || {
            jsonrpc::Error::invalid_params(
                core_rename::prepare_rename_refusal(&doc.text, pos.line, pos.character, &analysis)
                    .reason,
            )
        };
        if let std::ops::ControlFlow::Break(prepared) = self
            .original_command_prepare_tier(&uri, &doc, &analysis, pos)
            .await?
        {
            let prepared = match prepared {
                Some(prepared) => Some(prepared),
                None => self.advised_prepare(&uri, &doc, &analysis, pos).await?,
            };
            return prepared.map(Some).ok_or_else(refusal_error);
        }
        let text = doc.text.clone();
        let analysis_for_worker = analysis.clone();
        // A rename started from a `-force`-shadowed call must offer the
        // definition that call reaches, not the local one the import deleted —
        // the same view definition uses.
        let exports = self.session.workspace.export_snapshot().await;
        let uri_key = uri.as_str().to_owned();
        let result = crate::rt::spawn_blocking(move || {
            core_rename::prepare_rename_in_program(
                &text,
                pos.line,
                pos.character,
                &analysis_for_worker,
                tcl_ide_names::call_resolution::CallResolution::document_only().in_program(
                    tcl_ide_names::call_resolution::ProgramExports {
                        uri: &uri_key,
                        oracle: exports.as_ref(),
                    },
                ),
            )
        })
        .await
        .map_err(|err| jsonrpc::Error {
            code: jsonrpc::ErrorCode::InternalError,
            message: format!("prepare_rename worker panicked: {err}").into(),
            data: None,
        })?;
        if let Some(p) = result {
            return Ok(Some(PrepareRenameResponse::RangeWithPlaceholder {
                range: lift_lsp_range(p.range),
                placeholder: p.placeholder,
            }));
        }
        if let ControlFlow::Break(prepared) = self
            .conditional_variable_prepare_tier(&uri, &doc, pos, conditional_uri_generation)
            .await?
        {
            return prepared.map(Some).ok_or_else(refusal_error);
        }
        if Self::original_namespace_cursor_retained(&doc.text, &analysis, pos)
            || tcl_ide_names::variable_symbol::select(&doc.text, &analysis, pos.line, pos.character)
                .is_break()
            || tcl_ide_names::method_symbol::select(&doc.text, &analysis, pos.line, pos.character)
                .is_break()
        {
            return Err(refusal_error());
        }
        // Consumer-document fall-through: the local analysis has no
        // declaration to anchor prepare on, but the cursor symbol may still
        // resolve through the workspace index (a sibling document or an
        // autoloaded library defines it) — exactly the case the rename
        // handler's workspace-resolved branch serves.  VS Code gates every
        // rename behind prepare, so refusing here would make that branch
        // unreachable from the editor.  Accept with the call-site word's own
        // range when the workspace resolves it.
        let Some(word_p) =
            core_rename::original_word_prepare_at(&doc.text, pos.line, pos.character, &analysis)
        else {
            return Err(refusal_error());
        };
        if !self
            .resolve_workspace_symbols_for_binding(&uri, &doc.text, &analysis, pos)
            .await?
            .is_empty()
        {
            return Ok(Some(PrepareRenameResponse::RangeWithPlaceholder {
                range: lift_lsp_range(word_p.range),
                placeholder: word_p.placeholder,
            }));
        }
        Err(refusal_error())
    }

    pub(crate) async fn serve_rename(
        &self,
        params: RenameParams,
    ) -> jsonrpc::Result<Option<WorkspaceEdit>> {
        // An index still being filled misses callers, and an edit that leaves
        // them behind breaks the program.
        self.wait_for_workspace_scan().await?;
        let answer = self.settled_rename(&params).await;
        let uncovered = match &answer {
            Ok(edit) => edit.is_none(),
            Err(refusal) => refused_for_member_coverage(refusal),
        };
        if uncovered && let Ok(Some(edit)) = Box::pin(self.rename_from_declaration(&params)).await {
            return Ok(Some(edit));
        }
        if let Ok(Some(edit)) = &answer
            && self
                .misses_word_at(edit, &params.text_document_position)
                .await?
        {
            return Err(rename_refusal_error(&core_rename_safety::RenameRefusal {
                reason: "cannot rename: the edit would leave the selected word as it is".to_owned(),
                range: None,
            }));
        }
        answer
    }

    /// Whether `edit` should change the word at `place` and does not. A plan
    /// that misses the word it started from misses other uses of the name too.
    /// An ensemble's subcommand may keep its word: `-map` gives it a name of
    /// its own.
    async fn misses_word_at(
        &self,
        edit: &WorkspaceEdit,
        place: &TextDocumentPositionParams,
    ) -> jsonrpc::Result<bool> {
        let (uri, position) = (&place.text_document.uri, place.position);
        let Some(changes) = &edit.changes else {
            return Ok(false);
        };
        let Some(doc) = self.read_document(uri).await? else {
            return Ok(false);
        };
        let Some(line) = doc.text.lines().nth(position.line as usize) else {
            return Ok(false);
        };
        let units: Vec<u16> = line.encode_utf16().collect();
        let cursor = (position.character as usize).min(units.len());
        let blank = |unit: &u16| matches!(unit, 0x09 | 0x20);
        let start = units[..cursor]
            .iter()
            .rposition(blank)
            .map_or(0, |at| at + 1);
        let end = units[cursor..]
            .iter()
            .position(blank)
            .map_or(units.len(), |at| cursor + at);
        let edits = changes.get(uri).map_or(&[][..], Vec::as_slice);
        let covered = edits.iter().any(|edit| {
            let (from, to) = (edit.range.start, edit.range.end);
            (from.line, from.character as usize) <= (position.line, end)
                && (position.line, start) <= (to.line, to.character as usize)
        });
        if covered {
            return Ok(false);
        }
        let word = tcl_ide_model::positions::find_word_span_at_position(
            &doc.text,
            position.line,
            position.character,
        );
        let offset = |at: Position| line_col_to_byte_offset(&doc.text, at.line, at.character);
        let same_spelling = edits.iter().any(|edit| {
            offset(edit.range.start)
                .zip(offset(edit.range.end))
                .and_then(|(from, to)| doc.text.get(from..to))
                .zip(word.as_ref())
                .is_some_and(|(old, (word, _, _))| {
                    old == tcl_syntax::naming::key_holder_and_tail(word).1
                })
        });
        if same_spelling || edits.is_empty() {
            return Ok(true);
        }
        let analysis = self
            .analysis_for(uri, doc.text.clone(), doc.dialect.clone())
            .await?;
        Ok(crate::navigation::position_is_command_head(
            &doc.text,
            position,
            &analysis,
            &doc.line_index,
        ))
    }

    /// The rename of the declaration the word names, where no plan starts at
    /// the word itself: a file sourced into two namespaces has one declaration
    /// for two command names. The edit must reach the word.
    async fn rename_from_declaration(
        &self,
        params: &RenameParams,
    ) -> jsonrpc::Result<Option<WorkspaceEdit>> {
        let place = &params.text_document_position;
        let uri = &place.text_document.uri;
        let Some(doc) = self.read_document(uri).await? else {
            return Ok(None);
        };
        let analysis = self
            .analysis_for(uri, doc.text.clone(), doc.dialect.clone())
            .await?;
        let mut sites = self
            .reference_locations(uri, &doc, &analysis, place.position, true)
            .await?;
        let uses = self
            .reference_locations(uri, &doc, &analysis, place.position, false)
            .await?;
        sites.retain(|site| !uses.contains(site));
        let [declaration] = sites.as_slice() else {
            return Ok(None);
        };
        let contains = |range: &Range| range.start <= place.position && place.position <= range.end;
        if declaration.uri == place.text_document.uri && contains(&declaration.range) {
            return Ok(None);
        }
        let edit = self
            .settled_rename(&RenameParams {
                text_document_position: TextDocumentPositionParams {
                    text_document: TextDocumentIdentifier {
                        uri: declaration.uri.clone(),
                    },
                    position: declaration.range.start,
                },
                new_name: params.new_name.clone(),
                work_done_progress_params: WorkDoneProgressParams::default(),
            })
            .await?;
        Ok(edit.filter(|edit| {
            edit.changes
                .as_ref()
                .and_then(|changes| changes.get(&place.text_document.uri))
                .is_some_and(|edits| edits.iter().any(|edit| contains(&edit.range)))
        }))
    }

    async fn settled_rename(
        &self,
        params: &RenameParams,
    ) -> jsonrpc::Result<Option<WorkspaceEdit>> {
        // A refusal computed against a workspace snapshot that moved during
        // the request says nothing about the current workspace: plan again.
        let mut answer = Ok(None);
        for attempt in 0..readonly_reference_reports::READONLY_CURRENCY_ATTEMPTS {
            if attempt != 0 {
                let _ = crate::rt::timeout(
                    readonly_reference_reports::source_views::SOURCE_VIEW_CONTENTION_BACKOFF,
                    self.session.live_publication.subscribe_progress(),
                )
                .await;
            }
            let mut plan = None;
            answer = self.rename_attempt(params.clone(), &mut plan).await;
            let Some(plan) = plan else {
                break;
            };
            if matches!(answer, Ok(Some(_))) || self.workspace_source_plan_is_current(plan).await {
                break;
            }
        }
        answer
    }
}
