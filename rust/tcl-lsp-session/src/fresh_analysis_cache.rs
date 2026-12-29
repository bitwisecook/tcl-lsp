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

//! Reuse of per-document fresh analyses keyed on their complete input
//! revision (user decision 2026-10-18T16:00Z, `Server108`; closed documents
//! included in a size-bounded LRU, decision 2026-10-19T11:00Z
//! `closed_document_analysis_cache`).
//!
//! A fresh analysis is a pure function of the document's bytes and dialect,
//! its checked path admission (which fixes the analyser's file path), and the
//! configured analyser inputs the driver resolved under one stable
//! analyser-inputs epoch and class-factory generation. A sidecar stub file is
//! the one disk input the analyser reads on its own; a sidecar change clears
//! the cache ([`FreshAnalysisCache::clear`]). Every hit is therefore the
//! analysis a recomputation would produce, so read-only requests re-analyse
//! only the documents whose input revision changed. A hit still passes the
//! same path-admission checks a fresh run does before it is handed out.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use ls_types::Uri;
use tcl_diagnostics::analyser::NonAsciiMode;
use tcl_unit::unit_scope::CallSiteEvidence;

use crate::Session;
use crate::analyser_inputs::ResourceAnalyserInputs;
use crate::db_state::SidecarRevision;

/// Entry cap. Open documents are a handful; the rest are closed documents a
/// workspace query touched.
const MAX_ENTRIES: usize = 512;

/// Cap on the retained source bytes, so a few very large files cannot pin an
/// unbounded amount of memory through their analyses.
const MAX_SOURCE_BYTES: usize = 64 * 1024 * 1024;

/// Cap on the source bytes behind retained read-only analyses, which each hold
/// a second analysis of a document.
const MAX_READONLY_SOURCE_BYTES: usize = 16 * 1024 * 1024;

/// Structure-only analyses serve the coarse semantic-token tier of open
/// documents, so a handful of slots is enough.
const MAX_STRUCTURE_ENTRIES: usize = 32;

/// The configured analyser inputs retained apart from their revision stamps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreshAnalyserInputs {
    pub disabled: HashSet<String>,
    pub non_ascii_mode: NonAsciiMode,
    pub extra_commands: HashSet<String>,
    pub pack_key: u64,
    pub resource: ResourceAnalyserInputs,
    pub workspace_declared_commands: Option<Arc<tcl_registry::model::DeclaredSurface>>,
    pub workspace_source_modules: Option<Arc<Vec<tcl_model::input::TrustedSourceModuleLoader>>>,
    pub workspace_class_defs: Option<Arc<tcl_binding::declarations::WorkspaceClassDefs>>,
}

/// Everything a fresh analysis of one document depends on.
#[derive(Debug, Clone)]
pub struct FreshAnalysisKey<A> {
    pub text: Arc<str>,
    pub dialect: String,
    pub path_admission: Arc<A>,
    pub analyser_inputs_epoch: u64,
    pub class_factory_generation: u64,
    pub inputs: FreshAnalyserInputs,
    pub resolved_input: Option<tcl_model::input::ResolvedAnalysisInput>,
}

impl<A: PartialEq> PartialEq for FreshAnalysisKey<A> {
    fn eq(&self, other: &Self) -> bool {
        self.analyser_inputs_epoch == other.analyser_inputs_epoch
            && self.class_factory_generation == other.class_factory_generation
            && self.dialect == other.dialect
            && (Arc::ptr_eq(&self.text, &other.text) || self.text == other.text)
            && self.path_admission == other.path_admission
            && self.inputs == other.inputs
            && self.resolved_input == other.resolved_input
    }
}

struct Entry<A, S> {
    key: FreshAnalysisKey<A>,
    seed: S,
}

/// Bounded least-recently-used map from a document URI to one analysis and the
/// input revision it was computed from.
struct Recent<A, S> {
    entries: HashMap<Uri, Entry<A, S>>,
    /// Least recently used first.
    order: VecDeque<Uri>,
    source_bytes: usize,
}

impl<A, S> Default for Recent<A, S> {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            source_bytes: 0,
        }
    }
}

impl<A, S> Recent<A, S> {
    fn get(&mut self, uri: &Uri, current: impl FnOnce(&Entry<A, S>) -> bool) -> Option<&S> {
        if !current(self.entries.get(uri)?) {
            return None;
        }
        if let Some(position) = self.order.iter().position(|queued| queued == uri)
            && let Some(queued) = self.order.remove(position)
        {
            self.order.push_back(queued);
        }
        self.entries.get(uri).map(|entry| &entry.seed)
    }

    fn insert(&mut self, uri: &Uri, entry: Entry<A, S>, max_source_bytes: usize) {
        self.remove(uri);
        let bytes = entry.key.text.len();
        if bytes > max_source_bytes {
            return;
        }
        self.source_bytes += bytes;
        self.entries.insert(uri.clone(), entry);
        self.order.push_back(uri.clone());
        while self.entries.len() > MAX_ENTRIES || self.source_bytes > max_source_bytes {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(entry) = self.entries.remove(&oldest) {
                self.source_bytes -= entry.key.text.len();
            }
        }
    }

    fn remove(&mut self, uri: &Uri) {
        if let Some(entry) = self.entries.remove(uri) {
            self.source_bytes -= entry.key.text.len();
            self.order.retain(|queued| queued != uri);
        }
    }
}

/// A read-only report's analysis and the call-site evidence joined into it.
struct ReadonlySeed<S> {
    evidence: Option<Arc<CallSiteEvidence>>,
    seed: S,
}

/// Latest fresh analysis of each document, with the input revision it was
/// computed from.
pub struct FreshAnalysisCache<A, S> {
    analyses: Recent<A, S>,
    /// Analyses built with a project's call-site evidence. A code action, code
    /// lens or reference request reads one per document it visits.
    readonly: Recent<A, ReadonlySeed<S>>,
    revision: Arc<SidecarRevision>,
    /// Structure-only analyses for the coarse token tier, which otherwise
    /// re-analysed the same text for every capture attempt of every request.
    structure: HashMap<Uri, Entry<A, S>>,
}

impl<A, S> Default for FreshAnalysisCache<A, S> {
    fn default() -> Self {
        Self {
            analyses: Recent::default(),
            readonly: Recent::default(),
            revision: Arc::default(),
            structure: HashMap::new(),
        }
    }
}

impl<A: PartialEq, S: Clone> FreshAnalysisCache<A, S> {
    /// The cached analysis of `uri` when it was computed from exactly `key`.
    pub fn get(&mut self, uri: &Uri, key: &FreshAnalysisKey<A>) -> Option<S> {
        self.analyses.get(uri, |entry| entry.key == *key).cloned()
    }

    /// Record `seed` as `uri`'s analysis for `key`, replacing any older
    /// revision of the same document.
    pub fn insert(&mut self, uri: &Uri, key: FreshAnalysisKey<A>, seed: S) {
        self.analyses
            .insert(uri, Entry { key, seed }, MAX_SOURCE_BYTES);
    }

    /// The cached read-only analysis of `uri` for exactly `key` and `evidence`.
    pub fn get_readonly(
        &mut self,
        uri: &Uri,
        key: &FreshAnalysisKey<A>,
        evidence: Option<&Arc<CallSiteEvidence>>,
    ) -> Option<S> {
        self.readonly
            .get(uri, |entry| {
                entry.key == *key && entry.seed.evidence.as_ref() == evidence
            })
            .map(|retained| retained.seed.clone())
    }

    /// Record `seed` as `uri`'s read-only analysis for `key` and `evidence`.
    pub fn insert_readonly(
        &mut self,
        uri: &Uri,
        key: FreshAnalysisKey<A>,
        evidence: Option<Arc<CallSiteEvidence>>,
        seed: S,
    ) {
        let seed = ReadonlySeed { evidence, seed };
        self.readonly
            .insert(uri, Entry { key, seed }, MAX_READONLY_SOURCE_BYTES);
    }

    /// The cached structure-only analysis of `uri` for exactly `key`.
    #[must_use]
    pub fn get_structure(&self, uri: &Uri, key: &FreshAnalysisKey<A>) -> Option<S> {
        let entry = self.structure.get(uri)?;
        (entry.key == *key).then(|| entry.seed.clone())
    }

    /// Record `seed` as `uri`'s structure-only analysis for `key`.
    pub fn insert_structure(&mut self, uri: &Uri, key: FreshAnalysisKey<A>, seed: S) {
        if key.text.len() > MAX_SOURCE_BYTES {
            self.structure.remove(uri);
            return;
        }
        if self.structure.len() >= MAX_STRUCTURE_ENTRIES && !self.structure.contains_key(uri) {
            self.structure.clear();
        }
        self.structure.insert(uri.clone(), Entry { key, seed });
    }

    /// Drop `uri`'s analyses, if any.
    pub fn remove(&mut self, uri: &Uri) {
        self.analyses.remove(uri);
        self.readonly.remove(uri);
    }

    /// Retain custody of the sidecar state before starting a worker.
    #[must_use]
    pub fn revision(&self) -> Arc<SidecarRevision> {
        Arc::clone(&self.revision)
    }

    #[must_use]
    pub fn is_current(&self, revision: &Arc<SidecarRevision>) -> bool {
        Arc::ptr_eq(&self.revision, revision)
    }

    #[must_use]
    pub fn published_revision(&self) -> Option<Arc<SidecarRevision>> {
        self.revision
            .is_published_current()
            .then(|| self.revision())
    }

    #[must_use]
    pub fn published_revision_is_current(&self, revision: &Arc<SidecarRevision>) -> bool {
        self.revision.is_published_current() && self.is_current(revision)
    }

    pub fn complete_sidecar_invalidation(&mut self, revision: &Arc<SidecarRevision>) {
        if self.is_current(revision) {
            self.revision.complete_invalidation();
        }
    }

    /// Drop every entry and retire workers started before the invalidation.
    /// Published database reads resume only after their sidecar epochs advance.
    pub fn clear(&mut self) {
        self.revision.retire();
        self.revision = Arc::new(SidecarRevision::unpublished());
        self.analyses = Recent::default();
        self.readonly = Recent::default();
        self.structure.clear();
    }
}

impl<D, P, A: PartialEq, S: Clone> Session<D, P, FreshAnalysisCache<A, S>> {
    /// Capture the sidecar revision before preparing a source read.
    #[must_use]
    pub fn sidecar_revision(&self) -> Arc<SidecarRevision> {
        self.fresh_analysis_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .revision()
    }

    /// Capture a sidecar revision whose inputs are available to database reads.
    #[must_use]
    pub fn published_sidecar_revision(&self) -> Option<Arc<SidecarRevision>> {
        self.fresh_analysis_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .published_revision()
    }
}
