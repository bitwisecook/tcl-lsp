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

//! Call-hierarchy edges that are known by name only.

use std::collections::HashSet;

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::positions::{byte_offset_at, span_to_range};
use tcl_ide_model::source_declaration::{OriginalDeclarationIdentity, OriginalDeclarationRole};
use tcl_ide_nav::original_call_hierarchy::{
    CallEdge, OriginalCallDocument, called_words, caller_at,
};
use tcl_lexer::{LineIndex, Span};
use tcl_lsp_session::positions::lift_lsp_range;
use tower_lsp_server::jsonrpc;
use tower_lsp_server::ls_types::{Location, Uri};

use crate::{Backend, DocumentState};

fn is_callable(identity: &OriginalDeclarationIdentity) -> bool {
    matches!(
        identity.role(),
        OriginalDeclarationRole::Procedure | OriginalDeclarationRole::Method(_)
    )
}

fn location_of(document: &OriginalCallDocument<'_>, uri: &Uri, span: Span) -> Location {
    let index = LineIndex::new_lsp(document.source);
    Location {
        uri: uri.clone(),
        range: lift_lsp_range(span_to_range(document.source, &index, span)),
    }
}

impl Backend {
    /// The calls that find-references lists for `target`, each with the
    /// declaration whose body holds it.
    pub(super) async fn named_incoming_calls(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        target: &OriginalDeclarationIdentity,
        documents: &[OriginalCallDocument<'_>],
    ) -> jsonrpc::Result<Vec<CallEdge>> {
        let Some(owner) = documents
            .iter()
            .find(|document| document.uri == uri.as_str())
            .filter(|_| is_callable(target))
        else {
            return Ok(Vec::new());
        };
        let declared = location_of(owner, uri, target.span());
        let locations = self
            .reference_locations(uri, doc, analysis, declared.range.start, false)
            .await?;
        let mut edges = Vec::new();
        for location in locations {
            let Some(document) = documents
                .iter()
                .find(|document| document.uri == location.uri.as_str())
            else {
                continue;
            };
            let index = LineIndex::new_lsp(document.source);
            let (start, end) = (location.range.start, location.range.end);
            let span = Span::new(
                byte_offset_at(&index, document.source, start.line, start.character),
                byte_offset_at(&index, document.source, end.line, end.character),
            );
            let Some(caller) = caller_at(document, span) else {
                continue;
            };
            // References of a method take in its overrides, which other
            // receivers run.
            if matches!(target.role(), OriginalDeclarationRole::Method(_))
                && !self
                    .compute_definition(&location.uri, start)
                    .await?
                    .contains(&declared)
            {
                continue;
            }
            edges.push((caller, target.clone(), span));
        }
        Ok(edges)
    }

    /// The declarations that the calls in the body of `caller` go to by
    /// go-to-definition.
    pub(super) async fn named_outgoing_calls(
        &self,
        uri: &Uri,
        caller: &OriginalDeclarationIdentity,
        documents: &[OriginalCallDocument<'_>],
    ) -> jsonrpc::Result<Vec<CallEdge>> {
        let Some(consumer) = documents
            .iter()
            .find(|document| document.uri == uri.as_str())
        else {
            return Ok(Vec::new());
        };
        let mut targets = Vec::new();
        for document in documents {
            let Ok(owner) = document.uri.parse::<Uri>() else {
                continue;
            };
            let rows = tcl_ide_names::declarations::original_declarations(
                document.uri,
                document.source,
                document.analysis,
            );
            targets.extend(
                rows.into_iter()
                    .flatten()
                    .filter(is_callable)
                    .map(|identity| (location_of(document, &owner, identity.span()), identity)),
            );
        }
        let tail = |name: &str| tcl_syntax::naming::key_tail(name).to_owned();
        let names = targets
            .iter()
            .map(|(_, identity)| tail(&identity.label()))
            .collect::<HashSet<_>>();
        let mut edges = Vec::new();
        for (span, text, is_head) in called_words(caller, consumer) {
            if !names.contains(&tail(&text)) {
                continue;
            }
            let position = location_of(consumer, uri, span).range.start;
            let locations = self.compute_definition(uri, position).await?;
            let mut found = targets.iter().filter(|(location, identity)| {
                locations.contains(location)
                    && (is_head || matches!(identity.role(), OriginalDeclarationRole::Method(_)))
            });
            if let (Some((_, target)), None) = (found.next(), found.next()) {
                edges.push((caller.clone(), target.clone(), span));
            }
        }
        Ok(edges)
    }
}
