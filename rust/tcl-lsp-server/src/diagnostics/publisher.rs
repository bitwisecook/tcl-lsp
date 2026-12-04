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

//! Pack notice assembly and completion state for diagnostics publications.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use ls_types::{Diagnostic, Uri};
use tcl_lsp_diagnostics::publisher::DiagnosticMailbox;
use tcl_registry::CommandRegistry;
use tokio::sync::Mutex;

use crate::client_sink::ClientSink;
use crate::current_diagnostics::DiagnosticCompletionEntry;
use crate::documents::DocumentPathAdmission;
use crate::workspace_diagnostic_sources::WorkspaceDiagnosticSources;
use crate::{vfs, workspace_diagnostic_sources};

pub(crate) use tcl_lsp_diagnostics::publisher::DiagnosticPublishOutcome;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) enum PackNoticeSourceOwner {
    Saved(vfs::SourcePathOrigin),
    Studio(Arc<DocumentPathAdmission>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct PackNoticeEntry {
    pub(in super::super) diagnostic: Diagnostic,
    pub(in super::super) source: Arc<str>,
    pub(in super::super) owner: PackNoticeSourceOwner,
}

pub(in super::super) struct PreparedPackNotice {
    pub(in super::super) uri: Uri,
    pub(in super::super) diagnostic: Diagnostic,
    pub(in super::super) source: Arc<str>,
    pub(in super::super) owner: PackNoticeSourceOwner,
    // Retain the original per-notice path array through the caller's map insert.
    pub(in super::super) _paths: [PathBuf; 1],
}

#[derive(Default)]
pub(in super::super) struct PackNoticePublication {
    pub(in super::super) seq: u64,
    pub(in super::super) packs: Option<Arc<tcl_spectcl::PackSet>>,
    pub(in super::super) overlays: Vec<Arc<CommandRegistry>>,
    pub(in super::super) by_uri: HashMap<Uri, Vec<PackNoticeEntry>>,
    /// The discovered files the loader read, and the trust it read them under:
    /// what the loader needs to read an open buffer as the same pack file.
    pub(in super::super) files: Vec<tcl_spectcl::PackFile>,
    pub(in super::super) workspace_trust: tcl_dialect::model::WorkspaceTrust,
}

/// Existing source and selected provider/publication owners for one notice merge.
#[derive(Clone, Copy)]
pub(in super::super) struct PackNoticeContext<'a> {
    pub(in super::super) uri: &'a Uri,
    pub(in super::super) source: &'a str,
    pub(in super::super) pack_seq: u64,
    pub(in super::super) packs: &'a Arc<tcl_spectcl::PackSet>,
    pub(in super::super) registry: &'a Arc<CommandRegistry>,
    pub(in super::super) store: &'a dyn vfs::SourceStore,
}

/// The loader's notices for `buffer` read as the pack file `uri` names, as
/// wire diagnostics at the buffer's own positions. Empty when the file is not
/// a discovered pack file the buffer can stand in for (a Spec Studio session
/// source keeps the exact-source rule).
fn buffer_pack_notices(
    notices: &PackNoticePublication,
    uri: &Uri,
    buffer: &str,
) -> Vec<Diagnostic> {
    let Some(file) = notices.files.iter().find(|file| {
        file.tier != tcl_spectcl::Tier::StudioOverride
            && crate::canonical_file_uri(&file.path).as_ref() == Some(uri)
    }) else {
        return Vec::new();
    };
    let trust = file.tier.trust_under(notices.workspace_trust);
    tcl_spectcl::pack::check_buffer(file.clone(), buffer, trust)
        .iter()
        .map(|notice| crate::spec_packs::pack_notice_diagnostic(notice, None))
        .collect()
}

pub(in super::super) struct DiagnosticPublisher {
    pub(in super::super) completion: Mutex<HashMap<Uri, DiagnosticCompletionEntry>>,
    mailbox: Arc<DiagnosticMailbox>,
    /// Current pack notices with their loader source and actual publication
    /// owners, rather than wire diagnostics keyed by URI alone.
    pub(in super::super) pack_notices: std::sync::Mutex<PackNoticePublication>,
}

impl DiagnosticPublisher {
    pub(in super::super) fn new(client: Arc<dyn ClientSink>) -> Self {
        Self {
            completion: Mutex::new(HashMap::new()),
            mailbox: Arc::new(DiagnosticMailbox::new(client)),
            pack_notices: std::sync::Mutex::new(PackNoticePublication::default()),
        }
    }

    /// Merge pack notices only when their loader image and installed registry
    /// are the exact owners used by this document report.
    pub(in super::super) fn with_pack_notices(
        &self,
        context: PackNoticeContext<'_>,
        diagnostics: Vec<Diagnostic>,
    ) -> Vec<Diagnostic> {
        self.with_pack_notices_during(context, diagnostics, |diagnostics| diagnostics)
    }

    /// Rejoin the selected provider source while the synchronous publication
    /// callback commits the assembled diagnostic set.
    pub(in super::super) fn with_pack_notices_during<R>(
        &self,
        context: PackNoticeContext<'_>,
        diagnostics: Vec<Diagnostic>,
        publish: impl FnOnce(Vec<Diagnostic>) -> R,
    ) -> R {
        self.with_pack_notices_and_sources_during(context, diagnostics, None, publish)
            .expect("empty required source set always admits base publication")
    }

    pub(super) fn with_pack_notices_and_sources_during<R>(
        &self,
        context: PackNoticeContext<'_>,
        diagnostics: Vec<Diagnostic>,
        required: Option<&WorkspaceDiagnosticSources>,
        publish: impl FnOnce(Vec<Diagnostic>) -> R,
    ) -> Option<R> {
        let PackNoticeContext {
            uri,
            source,
            pack_seq,
            packs,
            registry,
            store,
        } = context;
        let required = match required {
            Some(required) => required.inputs(store).ok()?,
            None => workspace_diagnostic_sources::WorkspaceDiagnosticSourceInputs::default(),
        };
        let mut publish = Some(publish);
        let mut diagnostics = Some(diagnostics);
        let notices = self
            .pack_notices
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if notices.seq != pack_seq
            || !notices
                .packs
                .as_ref()
                .is_some_and(|published| Arc::ptr_eq(published, packs))
            || !notices
                .overlays
                .iter()
                .any(|overlay| Arc::ptr_eq(overlay, registry))
        {
            return required.publish_base(store, &mut publish, &mut diagnostics);
        }
        let entries: Vec<_> = notices.by_uri.get(uri).into_iter().flatten().collect();
        let matching: Vec<_> = entries
            .iter()
            .copied()
            .filter(|notice| notice.source.as_ref() == source)
            .collect();
        // The buffer is ahead of the saved file the standing notices were read
        // from. A notice read from the saved image is dropped once the buffer
        // differs, and the loader's own reading of the buffer replaces it, at
        // buffer positions (README ruling 18 Nov).
        let buffer_notices = if matching.is_empty() && !entries.is_empty() {
            buffer_pack_notices(&notices, uri, source)
        } else {
            Vec::new()
        };
        if matching.is_empty() && buffer_notices.is_empty() {
            return required.publish_base(store, &mut publish, &mut diagnostics);
        }
        let saved_sources: Vec<_> = matching
            .iter()
            .filter_map(|notice| match &notice.owner {
                PackNoticeSourceOwner::Saved(origin) => Some((origin, notice.source.as_bytes())),
                PackNoticeSourceOwner::Studio(_) => None,
            })
            .collect();
        let mut studio_sources = Vec::new();
        let mut studio_inputs_available = true;
        for notice in &matching {
            if let PackNoticeSourceOwner::Studio(admission) = &notice.owner {
                if let Ok(path) = admission.current_saved_source_path(store) {
                    studio_sources.push((path, notice.source.as_bytes()));
                } else {
                    studio_inputs_available = false;
                    break;
                }
            }
        }
        let extra: Vec<_> = if matching.is_empty() {
            buffer_notices
        } else {
            matching
                .iter()
                .map(|notice| notice.diagnostic.clone())
                .collect()
        };
        let mut result = None;
        let mut commit = || {
            let mut assembled = diagnostics.take().expect("base report is available");
            assembled.extend(extra.iter().cloned());
            result = Some(publish.take().expect("publication callback is available")(
                assembled,
            ));
        };
        studio_sources.extend(required.saved.iter().copied());
        let checked = if !studio_inputs_available {
            Err(vfs::SourceUriPathUnavailable::ProviderUnavailable)
        } else if required.mappings.is_empty() {
            store.with_current_saved_source_inputs(&studio_sources, &saved_sources, &mut commit)
        } else {
            store.with_current_source_inputs(
                &required.mappings,
                &studio_sources,
                &saved_sources,
                &mut commit,
            )
        };
        if studio_inputs_available && checked.is_ok() {
            if let Some(result) = result {
                return Some(result);
            }
            unreachable!("a successful provider callback publishes exactly once");
        }
        required.publish_base(store, &mut publish, &mut diagnostics)
    }

    /// Replace the standing pack notices with a loader-backed publication and
    /// report every URI whose assembled report needs refreshing.
    pub(in super::super) fn set_pack_notices(
        &self,
        seq: u64,
        packs: Arc<tcl_spectcl::PackSet>,
        overlays: Vec<Arc<CommandRegistry>>,
        by_uri: HashMap<Uri, Vec<PackNoticeEntry>>,
        files: Vec<tcl_spectcl::PackFile>,
        workspace_trust: tcl_dialect::model::WorkspaceTrust,
    ) -> Vec<Uri> {
        let mut notices = self
            .pack_notices
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let publication_changed = notices.seq != seq
            || notices
                .packs
                .as_ref()
                .is_none_or(|old| !Arc::ptr_eq(old, &packs))
            || notices.overlays.len() != overlays.len()
            || notices
                .overlays
                .iter()
                .zip(&overlays)
                .any(|(old, fresh)| !Arc::ptr_eq(old, fresh));
        let mut touched: Vec<Uri> = notices
            .by_uri
            .keys()
            .filter(|uri| !by_uri.contains_key(*uri) || publication_changed)
            .cloned()
            .collect();
        touched.extend(
            by_uri
                .iter()
                .filter(|(uri, fresh)| {
                    publication_changed || notices.by_uri.get(*uri) != Some(*fresh)
                })
                .map(|(uri, _)| uri.clone()),
        );
        *notices = PackNoticePublication {
            seq,
            packs: Some(packs),
            overlays,
            by_uri,
            files,
            workspace_trust,
        };
        touched.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        touched.dedup();
        touched
    }

    /// Commit one publication and return an acknowledgement for its eventual
    /// delivery. A superseded pending item is explicitly settled as such, so
    /// its caller cannot emit a completion marker for a state never delivered.
    pub(in super::super) fn enqueue(
        &self,
        uri: Uri,
        diagnostics: Vec<Diagnostic>,
        version: Option<i32>,
        client_supports_pull: bool,
        announce: bool,
    ) -> tokio::sync::oneshot::Receiver<DiagnosticPublishOutcome> {
        self.enqueue_assembled(uri, diagnostics, version, client_supports_pull, announce)
    }

    /// [`Self::enqueue`] for a set the caller has already assembled — the pull
    /// path, which has to cache the same bytes it publishes and so merges the
    /// pack notices in itself.
    pub(in super::super) fn enqueue_assembled(
        &self,
        uri: Uri,
        diagnostics: Vec<Diagnostic>,
        version: Option<i32>,
        client_supports_pull: bool,
        announce: bool,
    ) -> tokio::sync::oneshot::Receiver<DiagnosticPublishOutcome> {
        self.mailbox
            .enqueue(uri, diagnostics, version, client_supports_pull, announce)
    }
}
