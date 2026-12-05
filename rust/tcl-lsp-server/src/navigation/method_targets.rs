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

//! Object-method targets for readonly navigation and hover.

use std::ops::ControlFlow;

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_assist::hover as core_hover;
use tcl_ide_assist::hover::Hover as CoreHover;
use tcl_ide_names::original_indexed_location::OriginalIndexedSourceLocation;
use tcl_ide_workspace::workspace_index as core_workspace_index;
use tower_lsp_server::ls_types::{Location, Position, Uri};

use crate::documents::{DocumentPathAdmission, DocumentSourceResult};
use crate::{Backend, DocumentState};

use super::{ReadonlyDeclarationLocation, ReadonlyDeclarationTarget};

impl Backend {
    /// Shared typed OO selection for readonly editor consumers. An exact
    /// retained operand with unavailable ownership is terminal; declaration
    /// candidates do not issue native dispatch or source editing authority.
    pub(in super::super) async fn original_method_candidate_at(
        &self,
        uri: &Uri,
        source: &str,
        analysis: &AnalysisResult,
        position: Position,
    ) -> DocumentSourceResult<
        std::ops::ControlFlow<Option<tcl_ide_names::method_symbol::OriginalMethodCandidate>>,
    > {
        use std::ops::ControlFlow;
        let query = match tcl_ide_names::method_symbol::select(
            source,
            analysis,
            position.line,
            position.character,
        ) {
            ControlFlow::Continue(()) => return Ok(ControlFlow::Continue(())),
            ControlFlow::Break(None) => return Ok(ControlFlow::Break(None)),
            ControlFlow::Break(Some(query)) => query,
        };
        let _rehoming = self.rehomed_index_guard().await?;
        let index = self.session.workspace.workspace_index.read().await;
        Ok(tcl_ide_names::method_symbol::candidate(
            &*index,
            uri.as_str(),
            &query,
        ))
    }

    pub(in super::super) async fn original_method_source_target(
        &self,
        caller: &(Uri, DocumentState, u64),
        analysis: &AnalysisResult,
        position: Position,
    ) -> DocumentSourceResult<std::ops::ControlFlow<Option<ReadonlyDeclarationTarget>>> {
        use std::ops::ControlFlow;
        let Some(input) = analysis.resolved_input.as_ref() else {
            return Ok(ControlFlow::Break(None));
        };
        let query = match tcl_ide_names::method_symbol::select(
            &caller.1.text,
            analysis,
            position.line,
            position.character,
        ) {
            ControlFlow::Continue(()) => return Ok(ControlFlow::Continue(())),
            ControlFlow::Break(None) => return Ok(ControlFlow::Break(None)),
            ControlFlow::Break(Some(query)) => query,
        };
        let candidate = {
            let _rehoming = self.rehomed_index_guard().await?;
            let index = self.session.workspace.workspace_index.read().await;
            if index.source_analysis_input(caller.0.as_str()) != Some(input) {
                return Ok(ControlFlow::Break(None));
            }
            match tcl_ide_names::method_symbol::candidate(&*index, caller.0.as_str(), &query) {
                ControlFlow::Continue(()) => return Ok(ControlFlow::Continue(())),
                ControlFlow::Break(None) => return Ok(ControlFlow::Break(None)),
                ControlFlow::Break(Some(candidate)) => candidate,
            }
        };
        let Ok(uri) = candidate.uri().parse::<Uri>() else {
            return Ok(ControlFlow::Break(None));
        };
        let generation = self.live_publication_uri_generation(&uri);
        let Some(document) = self.read_document(&uri).await? else {
            return Ok(ControlFlow::Break(None));
        };
        if candidate.declaration_image() != &tcl_lexer::SourceImage::document(&document.text) {
            return Ok(ControlFlow::Break(None));
        }
        let current = self
            .analysis_for(&uri, document.text.clone(), document.dialect.clone())
            .await?;
        if current.resolved_input.as_ref() != Some(input) {
            return Ok(ControlFlow::Break(None));
        }
        let Some(identity) = tcl_ide_names::declarations::member_candidate_identity(
            uri.as_str(),
            &document.text,
            &current,
            &candidate,
        ) else {
            return Ok(ControlFlow::Break(None));
        };
        let Some(context) =
            core_workspace_index::WorkspaceDiagnosticSourceContext::for_analysis(&current)
        else {
            return Ok(ControlFlow::Break(None));
        };
        let Some(location) = OriginalIndexedSourceLocation::from_declaration(&context, &identity)
        else {
            return Ok(ControlFlow::Break(None));
        };
        Ok(ControlFlow::Break(Some(ReadonlyDeclarationTarget {
            uri,
            document,
            analysis: current,
            generation,
            location: ReadonlyDeclarationLocation::OriginalMethod {
                location: Box::new(location),
                caller_uri: caller.0.as_str().to_owned(),
                input: input.clone(),
                query: Box::new(query),
                candidate: Box::new(candidate),
            },
        })))
    }

    pub(in super::super) async fn original_method_locations_for_snapshot(
        &self,
        caller: (Uri, DocumentState, u64),
        analysis: &AnalysisResult,
        position: Position,
        epoch: u64,
    ) -> DocumentSourceResult<std::ops::ControlFlow<Vec<Location>>> {
        use std::ops::ControlFlow;
        let target = match self
            .original_method_source_target(&caller, analysis, position)
            .await?
        {
            ControlFlow::Continue(()) => return Ok(ControlFlow::Continue(())),
            ControlFlow::Break(None) => return Ok(ControlFlow::Break(Vec::new())),
            ControlFlow::Break(Some(target)) => target,
        };
        Ok(ControlFlow::Break(
            self.resolve_current_declaration_locations(caller, vec![target], epoch)
                .await?,
        ))
    }

    pub(in super::super) async fn original_pattern_hover_for_snapshot(
        &self,
        caller: (Uri, DocumentState, u64),
        analysis: &AnalysisResult,
        position: Position,
        epoch: u64,
    ) -> DocumentSourceResult<Option<CoreHover>> {
        // An authentic query rejected by the workspace or target-source join
        // stays terminal. Only the local selector's own abstention can ask
        // the independently sealed Registry operand provider.
        if !matches!(
            tcl_ide_names::method_symbol::select(
                &caller.1.text,
                analysis,
                position.line,
                position.character,
            ),
            ControlFlow::Break(None)
        ) {
            return Ok(None);
        }
        let Some(input) = analysis.resolved_input.as_ref() else {
            return Ok(None);
        };
        let context = input.context_registry();
        let Some(source) = self.class_type_source(&caller.0, caller.1, caller.2).await else {
            return Ok(None);
        };
        let Some(saved) = self.readonly_saved_sources(&[&source]).await? else {
            return Ok(None);
        };
        let _inputs = self.session.database.analyser_inputs_gate.read().await;
        let _rehoming = self.session.workspace.rehoming_gate.lock().await;
        let documents = self
            .session
            .documents
            .lock("original_pattern_hover_publish")
            .await;
        if self.diag_inputs_epoch() != epoch
            || !source.matches_open_documents(&documents)
            || self.live_publication_uri_generation(&source.uri) != source.uri_generation
        {
            return Ok(None);
        }
        let Some(admission) = source.document.path_admission.as_ref() else {
            return Ok(None);
        };
        admission.check_for(&source.uri, self.session.store.as_ref())?;
        let Ok(index) = self.session.workspace.workspace_index.try_read() else {
            return Ok(None);
        };
        if index.source_analysis_input(source.uri.as_str()) != Some(input) {
            return Ok(None);
        }
        let selected = saved
            .iter()
            .map(|saved| (saved.admission.as_ref(), saved.bytes.as_slice()))
            .collect::<Vec<_>>();
        DocumentPathAdmission::with_current_saved_sources(
            &selected,
            self.session.store.as_ref(),
            || {
                core_hover::registry_pattern_format_hover_in_workspace(
                    &source.document.text,
                    position.line,
                    position.character,
                    analysis,
                    context.commands().facts(),
                    &index,
                )
            },
        )
        .map_err(Into::into)
    }

    pub(in super::super) async fn original_method_hover_for_snapshot(
        &self,
        caller: (Uri, DocumentState, u64),
        analysis: &AnalysisResult,
        position: Position,
        epoch: u64,
    ) -> DocumentSourceResult<std::ops::ControlFlow<Option<CoreHover>>> {
        use std::ops::ControlFlow;
        let target = match self
            .original_method_source_target(&caller, analysis, position)
            .await?
        {
            ControlFlow::Continue(()) => return Ok(ControlFlow::Continue(())),
            ControlFlow::Break(None) => {
                return Ok(ControlFlow::Break(
                    self.original_pattern_hover_for_snapshot(caller, analysis, position, epoch)
                        .await?,
                ));
            }
            ControlFlow::Break(Some(target)) => target,
        };
        let ReadonlyDeclarationLocation::OriginalMethod { candidate, .. } = &target.location else {
            return Ok(ControlFlow::Break(None));
        };
        let candidate = candidate.clone();
        let mut rendered = self
            .with_current_declaration_sources(
                caller,
                vec![target],
                epoch,
                |_, document, analysis, _| {
                    core_hover::declared_member_hover(&document.text, analysis, &candidate)
                        .or_else(|| candidate.hover())
                },
            )
            .await?;
        Ok(ControlFlow::Break(rendered.pop()))
    }
}
