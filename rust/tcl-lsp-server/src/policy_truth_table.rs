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

//! The language server's code-action pass over the diagnostic-policy truth
//! table (`docs/design/compiler/diagnostic-policy.md` § The truth table).
//! Public LSP tests cover published diagnostics and `tcl-lsp.optimiseDocument`;
//! this source test checks which fixes the lightbulb offers ([`check`]).

use std::str::FromStr;

use tcl_ide_diagnostics_fixtures::diagnostic_policy::truth_table::{
    ActionView, Observed, ObservedState, ROWS, Row, Surface, check, offered,
};
use tower_lsp_server::LanguageServer;
use tower_lsp_server::ls_types::{
    CodeActionContext, CodeActionOrCommand, CodeActionParams, DidOpenTextDocumentParams,
    DocumentChanges, OneOf, PartialResultParams, Position, Range, TextDocumentIdentifier,
    TextDocumentItem, Uri, WorkDoneProgressParams,
};

use crate::tests::test_backend;
use crate::{Backend, PolicyLayers};

/// The row's three layers as the session's, the slot as the editor layer.
fn session_layers(row: &Row) -> PolicyLayers {
    PolicyLayers {
        global: Row::layer(row.global),
        editor: Row::layer(row.slot),
        project: Row::layer(row.project),
    }
}

/// A backend configured with `layers`, holding the row's document at
/// `file:///truth/<name>.tcl` — with its decode report for a `bytes` row —
/// and the document's text.
async fn backend_holding(row: &Row, layers: &PolicyLayers) -> (Backend, Uri, String) {
    let backend = test_backend();
    backend.apply_session_layers(layers).await.unwrap();
    let uri = Uri::from_str(&format!("file:///truth/{}.tcl", row.name)).expect("a file URI");
    let (text, decode) = row.text();
    row.dialect
        .clone_into(&mut *backend.session.dialects.default_dialect.lock().await);
    let item = TextDocumentItem::new(uri.clone(), "tcl".to_owned(), 1, text.clone());
    backend
        .did_open(DidOpenTextDocumentParams {
            text_document: item,
        })
        .await;
    let mut documents = backend.session.documents.lock("truth-table").await;
    let doc = documents.get_mut(&uri).expect("the opened document");
    assert_eq!(doc.dialect, row.dialect, "row `{}`", row.name);
    doc.decode_report = decode;
    drop(documents);
    (backend, uri, text)
}

/// The lightbulb over the whole document offers a subject's fix exactly
/// when the row shows the subject: the brace refactor for W100, the
/// shimmer `# noqa` action for S100, the fold quick-fix for O101.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_row_offers_fixes_for_shown_findings_only() {
    let mut failures: Vec<String> = Vec::new();
    for row in ROWS.iter().filter(|row| row.runs_on(Surface::LspActions)) {
        let (backend, uri, text) = Box::pin(backend_holding(row, &session_layers(row))).await;
        let end_line = u32::try_from(text.lines().count()).expect("a small program");
        let actions = backend
            .code_action(CodeActionParams {
                text_document: TextDocumentIdentifier { uri: uri.clone() },
                range: Range::new(Position::new(0, 0), Position::new(end_line, 0)),
                context: CodeActionContext::default(),
                work_done_progress_params: WorkDoneProgressParams::default(),
                partial_result_params: PartialResultParams::default(),
            })
            .await
            .expect("the code-action request succeeds")
            .unwrap_or_default();
        let views: Vec<ActionView<'_>> = actions
            .iter()
            .filter_map(|action| match action {
                CodeActionOrCommand::CodeAction(action) => Some(action),
                CodeActionOrCommand::Command(_) => None,
            })
            .map(|action| ActionView {
                title: &action.title,
                kind: action.kind.as_ref().map_or("", |kind| kind.as_str()),
                edits: action
                    .edit
                    .as_ref()
                    .and_then(|edit| edit.document_changes.as_ref())
                    .into_iter()
                    .flat_map(|changes| match changes {
                        DocumentChanges::Edits(edits) => edits.as_slice(),
                        DocumentChanges::Operations(_) => &[],
                    })
                    .filter(|change| change.text_document.uri == uri)
                    .flat_map(|change| &change.edits)
                    .filter_map(|edit| match edit {
                        OneOf::Left(edit) => Some(edit),
                        OneOf::Right(_) => None,
                    })
                    .map(|edit| (edit.range.start.line + 1, edit.new_text.as_str()))
                    .collect(),
            })
            .collect();
        let observed: Vec<Observed> = row
            .expected(Surface::LspActions)
            .iter()
            .filter_map(|expect| {
                let line = expect.line?;
                Some(Observed {
                    code: expect.code,
                    line: Some(line),
                    state: ObservedState::Offered(offered(expect.code, line, &views)),
                })
            })
            .collect();
        if let Err(failure) = check(row, Surface::LspActions, &observed) {
            failures.push(failure);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
