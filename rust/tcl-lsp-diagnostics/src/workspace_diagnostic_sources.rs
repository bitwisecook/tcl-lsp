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

//! Actual source declarations consulted by workspace diagnostic refinement.

use std::collections::HashMap;
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ls_types::{Diagnostic, Uri};
use tcl_ide_workspace::workspace_index as core_workspace_index;
use tcl_lsp_documents::document_state::{DocumentPublication, DocumentState};
use tcl_lsp_documents::path_admission::{DocumentPathAdmission, DocumentPathUnavailable};
use tcl_lsp_session::rt;
use tcl_lsp_session::source_inputs::PublishedSourcePath;
use tcl_source_store as vfs;

use crate::DiagnosticUnavailable;

struct WorkspaceDiagnosticSource<Dependencies> {
    candidate: core_workspace_index::LogicalWorkspaceCommandCandidate,
    uri: Uri,
    document: Option<DocumentState<Dependencies>>,
    admission: Arc<DocumentPathAdmission>,
    saved_bytes: Option<Vec<u8>>,
}

struct WorkspaceConfigurations<Dependencies> {
    root: PathBuf,
    is_bigip_dialect: fn(&str) -> bool,
    documents: HashMap<Uri, DocumentState<Dependencies>>,
}

fn workspace_configuration_documents<'a, Dependencies>(
    documents: &'a HashMap<Uri, DocumentState<Dependencies>, impl BuildHasher>,
    root: &'a Path,
    is_bigip_dialect: fn(&str) -> bool,
) -> impl Iterator<Item = (&'a Uri, &'a DocumentState<Dependencies>)> {
    documents.iter().filter(move |(_, document)| {
        is_bigip_dialect(&document.dialect)
            && !document.backing_file_deleted
            && !tcl_source_store::source_decode::should_abstain(document.decode_report.as_ref())
            && document
                .path_admission
                .as_ref()
                .and_then(|admission| admission.path())
                .is_some_and(|path| path.starts_with(root))
    })
}

/// Actual workspace source revisions consulted by a diagnostic report.
pub struct WorkspaceDiagnosticSources<Dependencies> {
    selected: Vec<WorkspaceDiagnosticSource<Dependencies>>,
    configurations: Option<WorkspaceConfigurations<Dependencies>>,
}

impl<Dependencies> Default for WorkspaceDiagnosticSources<Dependencies> {
    fn default() -> Self {
        Self {
            selected: Vec::new(),
            configurations: None,
        }
    }
}

impl<Dependencies> WorkspaceDiagnosticSources<Dependencies> {
    /// Whether this report captured neither command sources nor configurations.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.selected.is_empty() && self.configurations.is_none()
    }

    /// Called while the actual document and index query guards are both held.
    /// Capturing a later same-text document would renew an older source issuer.
    ///
    /// # Errors
    /// Refuses stale candidates, pending buffers and unavailable source context.
    pub fn capture(
        candidates: &[core_workspace_index::LogicalWorkspaceCommandCandidate],
        index: &core_workspace_index::WorkspaceIndex,
        documents: &HashMap<Uri, DocumentState<Dependencies>, impl BuildHasher>,
        published: &HashMap<Uri, PublishedSourcePath<DocumentPathAdmission>, impl BuildHasher>,
        store: &dyn vfs::SourceStore,
    ) -> Result<Self, DiagnosticUnavailable>
    where
        Dependencies: Clone,
    {
        let mut selected = Vec::new();
        for candidate in candidates {
            if !index.logical_command_candidate_is_current(candidate) {
                return Err(DiagnosticUnavailable::Stale);
            }
            let uri = candidate
                .uri()
                .parse::<Uri>()
                .map_err(|_| DiagnosticUnavailable::Context)?;
            let document = documents.get(&uri).cloned();
            let admission = if let Some(document) = &document {
                let current = document.clone().normalised_for_analysis();
                if tcl_source_store::source_decode::should_abstain(current.decode_report.as_ref()) {
                    return Err(DiagnosticUnavailable::Context);
                }
                if current.publication != DocumentPublication::Indexed {
                    return Err(DiagnosticUnavailable::Pending);
                }
                if current.backing_file_deleted
                    || candidate.source_image().bytes() != current.text.as_bytes()
                {
                    return Err(DiagnosticUnavailable::Stale);
                }
                current
                    .path_admission
                    .clone()
                    .ok_or(DiagnosticUnavailable::Context)?
            } else {
                Arc::clone(
                    &published
                        .get(&uri)
                        .ok_or(DiagnosticUnavailable::Context)?
                        .admission,
                )
            };
            admission
                .check_for(&uri, store)
                .map_err(|_| DiagnosticUnavailable::Context)?;
            selected.push(WorkspaceDiagnosticSource {
                candidate: candidate.clone(),
                uri,
                document,
                admission,
                saved_bytes: None,
            });
        }
        Ok(Self {
            selected,
            configurations: None,
        })
    }

    /// Retain the current BIG-IP source buffers in the caller's workspace folder.
    /// A same-path document replacement cannot renew the captured source.
    ///
    /// # Errors
    /// Returns a context failure if the provider refuses a selected admission.
    pub fn capture_configurations(
        &mut self,
        documents: &HashMap<Uri, DocumentState<Dependencies>, impl BuildHasher>,
        root: &Path,
        store: &dyn vfs::SourceStore,
        is_bigip_dialect: fn(&str) -> bool,
    ) -> Result<(), DiagnosticUnavailable>
    where
        Dependencies: Clone,
    {
        let mut providers = HashMap::new();
        for (uri, state) in workspace_configuration_documents(documents, root, is_bigip_dialect) {
            let admission = state
                .path_admission
                .as_ref()
                .ok_or(DiagnosticUnavailable::Context)?;
            admission
                .check_for(uri, store)
                .map_err(|_| DiagnosticUnavailable::Context)?;
            providers.insert(uri.clone(), state.clone());
        }
        self.configurations = Some(WorkspaceConfigurations {
            root: root.to_owned(),
            is_bigip_dialect,
            documents: providers,
        });
        Ok(())
    }

    /// Borrow the retained BIG-IP configuration text.
    pub fn configuration_texts(&self) -> impl Iterator<Item = &str> {
        self.configurations
            .iter()
            .flat_map(|sources| sources.documents.values())
            .map(|source| source.text.as_ref())
    }

    /// Read only the exact selected saved inputs, after releasing query guards.
    ///
    /// # Errors
    /// Refuses changed images, unavailable source context and worker failures.
    pub async fn read_saved(
        &mut self,
        store: &Arc<dyn vfs::SourceStore>,
        encoding: tcl_cmd_core::encoding::ScriptEncoding,
    ) -> Result<(), DiagnosticUnavailable> {
        for selected in &mut self.selected {
            if selected.document.is_some() {
                continue;
            }
            let path = selected
                .admission
                .path()
                .ok_or(DiagnosticUnavailable::Context)?
                .to_owned();
            let store = Arc::clone(store);
            let bytes = rt::spawn_blocking(move || store.read(&path))
                .await
                .map_err(|_| DiagnosticUnavailable::ProviderError)?
                .map_err(|_| DiagnosticUnavailable::Context)?;
            let (text, decoding) =
                tcl_source_store::source_decode::decode_source_as(&bytes, encoding);
            if tcl_source_store::source_decode::should_abstain(Some(&decoding)) {
                return Err(DiagnosticUnavailable::Context);
            }
            if tcl_lexer::normalise_lone_cr(&text).as_bytes()
                != selected.candidate.source_image().bytes()
            {
                return Err(DiagnosticUnavailable::Stale);
            }
            selected.saved_bytes = Some(bytes);
        }
        Ok(())
    }

    /// Reborrow actual source revisions and declaration allocation membership.
    /// The caller retains both guards through the subsequent source callback.
    #[must_use]
    pub fn matches(
        &self,
        documents: &HashMap<Uri, DocumentState<Dependencies>, impl BuildHasher>,
        index: &core_workspace_index::WorkspaceIndex,
    ) -> bool {
        self.configurations.as_ref().is_none_or(|capture| {
            let mut seen = 0;
            let current = workspace_configuration_documents(
                documents,
                &capture.root,
                capture.is_bigip_dialect,
            )
            .all(|(uri, state)| {
                seen += 1;
                capture
                    .documents
                    .get(uri)
                    .is_some_and(|retained| same_document_revision(retained, state))
            });
            current && seen == capture.documents.len()
        }) && self.selected.iter().all(|selected| {
            if !index.logical_command_candidate_is_current(&selected.candidate) {
                return false;
            }
            match (&selected.document, documents.get(&selected.uri)) {
                (Some(retained), Some(current)) => {
                    same_document_revision(retained, current)
                        && current.publication == DocumentPublication::Indexed
                        && !current.backing_file_deleted
                        && current
                            .path_admission
                            .as_ref()
                            .is_some_and(|admission| Arc::ptr_eq(admission, &selected.admission))
                }
                (None, None) => selected.saved_bytes.is_some(),
                _ => false,
            }
        })
    }

    /// Borrow the admitted path mappings and exact saved images for publication.
    ///
    /// # Errors
    /// Returns the path refusal reported by the selected provider.
    pub fn inputs<'a>(
        &'a self,
        store: &dyn vfs::SourceStore,
    ) -> Result<WorkspaceDiagnosticSourceInputs<'a>, DocumentPathUnavailable> {
        let mut mappings = Vec::new();
        let mut saved = Vec::new();
        for selected in &self.selected {
            selected.admission.check_for(&selected.uri, store)?;
            if selected.document.is_some() && !selected.admission.has_filesystem_path() {
                continue;
            }
            let path = selected.admission.current_saved_source_path(store)?;
            mappings.push(path);
            if let Some(bytes) = &selected.saved_bytes {
                saved.push((path, bytes.as_slice()));
            }
        }
        for (uri, state) in self
            .configurations
            .iter()
            .flat_map(|sources| &sources.documents)
        {
            let admission = state.path_admission.as_ref();
            debug_assert!(admission.is_some(), "captured configuration admission");
            let admission = admission.ok_or_else(|| DocumentPathUnavailable::Store {
                uri: uri.clone(),
                cause: vfs::SourceUriPathUnavailable::ProviderUnavailable,
            })?;
            admission.check_for(uri, store)?;
            mappings.push(admission.current_saved_source_path(store)?);
        }
        Ok(WorkspaceDiagnosticSourceInputs { mappings, saved })
    }
}

fn same_document_revision<Dependencies>(
    retained: &DocumentState<Dependencies>,
    current: &DocumentState<Dependencies>,
) -> bool {
    current.revision == retained.revision
        && current.version == retained.version
        && current.text == retained.text
        && current.dialect == retained.dialect
        && current.dialect_resolution_generation == retained.dialect_resolution_generation
        && current.resolved_dialect_generation == retained.resolved_dialect_generation
        && match (
            retained.path_admission.as_ref(),
            current.path_admission.as_ref(),
        ) {
            (Some(left), Some(right)) => Arc::ptr_eq(left, right),
            (None, None) => true,
            _ => false,
        }
}

/// Path mappings and exact saved images borrowed from a workspace capture.
#[derive(Default)]
pub struct WorkspaceDiagnosticSourceInputs<'a> {
    /// Path mappings to validate before publishing.
    pub mappings: Vec<&'a vfs::SourceUriPath>,
    /// Saved inputs to compare byte for byte before publishing.
    pub saved: Vec<(&'a vfs::SourceUriPath, &'a [u8])>,
}

impl WorkspaceDiagnosticSourceInputs<'_> {
    /// Publish the base report while its consulted source inputs are current.
    pub fn publish_base<R, F: FnOnce(Vec<Diagnostic>) -> R>(
        &self,
        store: &dyn vfs::SourceStore,
        publish: &mut Option<F>,
        diagnostics: &mut Option<Vec<Diagnostic>>,
    ) -> Option<R> {
        let mut result = None;
        let mut commit = || {
            debug_assert!(
                publish.is_some() && diagnostics.is_some(),
                "the publication callback and base report are available"
            );
            if let Some((publish, diagnostics)) = publish.take().zip(diagnostics.take()) {
                result = Some(publish(diagnostics));
            }
        };
        if self.mappings.is_empty() && self.saved.is_empty() {
            commit();
        } else if store
            .with_current_source_inputs(&self.mappings, &self.saved, &[], &mut commit)
            .is_err()
        {
            return None;
        }
        result
    }
}

impl<Dependencies> WorkspaceDiagnosticSources<Dependencies> {
    /// Join caller admissions and all consulted saved-provider images once.
    /// Callers retain their actual documents/index/input guards through publish.
    ///
    /// # Errors
    /// Returns the path or saved-image refusal reported by the provider.
    pub fn with_current_batch<T>(
        sources: &[&Self],
        admissions: &[&DocumentPathAdmission],
        store: &dyn vfs::SourceStore,
        mut publish: impl FnMut() -> T,
    ) -> Result<T, DocumentPathUnavailable> {
        if sources.iter().all(|sources| sources.is_empty()) {
            return DocumentPathAdmission::with_current(admissions, store, publish);
        }
        let Some(uri) = admissions
            .first()
            .map(|admission| admission.uri())
            .or_else(|| {
                sources.iter().find_map(|sources| {
                    sources
                        .selected
                        .first()
                        .map(|source| &source.uri)
                        .or_else(|| sources.configurations.as_ref()?.documents.keys().next())
                })
            })
        else {
            // An empty configuration capture carries no source inputs.
            return Ok(publish());
        };
        let mut mappings = Vec::new();
        let mut saved = Vec::new();
        for admission in admissions {
            admission.check_current(store)?;
            if admission.has_filesystem_path() {
                mappings.push(admission.current_saved_source_path(store)?);
            }
        }
        for sources in sources {
            let inputs = sources.inputs(store)?;
            mappings.extend(inputs.mappings);
            saved.extend(inputs.saved);
        }
        if mappings.is_empty() && saved.is_empty() {
            return Ok(publish());
        }
        let mut result = None;
        store
            .with_current_source_inputs(&mappings, &saved, &[], &mut || result = Some(publish()))
            .map_err(|cause| DocumentPathUnavailable::Store {
                uri: uri.clone(),
                cause,
            })?;
        result.ok_or_else(|| DocumentPathUnavailable::Store {
            uri: uri.clone(),
            cause: vfs::SourceUriPathUnavailable::ProviderUnavailable,
        })
    }
}
