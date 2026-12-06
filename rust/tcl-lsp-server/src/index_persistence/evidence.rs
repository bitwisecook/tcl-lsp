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

//! Per-file contributions to project call-site evidence.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tcl_compiler::unit_scope::CallSiteEvidence;
use tcl_lsp_core::workspace_index::persistence;
use tcl_lsp_db::CompilerDiagnostics;

use super::writer::{Job, PendingArtifact, Target, Writer};
use crate::vfs::SourceStore;

pub(super) const KEY: u128 = u128::from_le_bytes(*b"TCL-SEMANTICS-01");
const MAX_ROWS: usize = 65_536;

#[derive(Serialize, Deserialize)]
struct Row<T> {
    input: u128,
    facts: T,
}

type Rows<T> = BTreeMap<String, Row<T>>;
type Pending<T> = BTreeMap<String, (u128, u128, Arc<T>)>;

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    calls: Rows<CallSiteEvidence>,
    diagnostics: Rows<Vec<u8>>,
}

#[derive(Default)]
struct State {
    encoded: Option<Vec<u8>>,
    saved: Saved,
    calls: Pending<CallSiteEvidence>,
    diagnostics: Pending<CompilerDiagnostics>,
}

impl State {
    fn decode(&mut self) {
        if let Some(bytes) = self.encoded.take() {
            self.saved = serde_json::from_slice(&bytes).unwrap_or_default();
        }
    }
}

pub(super) struct EvidenceCache {
    target: Arc<Target>,
    runtime: tokio::runtime::Handle,
    client: crate::Client,
    writer: Writer,
    source: Arc<dyn SourceStore>,
    roots: Vec<String>,
    diagnostics_overlay: Option<u64>,
    state: Arc<Mutex<State>>,
}

// Query cancellation cannot expose partially decoded rows. The mutable
// snapshots are exchanged under the mutex and each saved row has its own key.
impl std::panic::RefUnwindSafe for EvidenceCache {}

impl EvidenceCache {
    pub(super) fn new(
        target: Arc<Target>,
        writer: Writer,
        client: crate::Client,
        source: Arc<dyn SourceStore>,
        roots: Vec<String>,
        diagnostics_overlay: Option<u64>,
        encoded: Option<Vec<u8>>,
    ) -> Option<Self> {
        Some(Self {
            target,
            runtime: tokio::runtime::Handle::try_current().ok()?,
            client,
            writer,
            source,
            roots,
            diagnostics_overlay,
            state: Arc::new(Mutex::new(State {
                encoded,
                ..State::default()
            })),
        })
    }

    fn covers(&self, path: &str) -> bool {
        self.target.enabled()
            && crate::canonical_file_uri(Path::new(path)).is_some_and(|uri| {
                self.roots
                    .iter()
                    .any(|root| crate::uri_under_folder(uri.as_str(), root))
            })
    }
}

impl tcl_lsp_db::CallSiteSnapshots for EvidenceCache {
    fn get(&self, path: &str, key: u128) -> Option<Arc<CallSiteEvidence>> {
        if tcl_registry::pack_hooks::has_dispatched_hook() || !self.covers(path) {
            return None;
        }
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.decode();
        if let Some((pending, _, evidence)) = state.calls.get(path)
            && *pending == key
        {
            return Some(Arc::clone(evidence));
        }
        let row = state.saved.calls.get(path).filter(|row| row.input == key)?;
        Some(Arc::new(row.facts.clone()))
    }

    fn record(&self, path: &str, key: u128, text: u128, evidence: Arc<CallSiteEvidence>) {
        if tcl_registry::pack_hooks::has_dispatched_hook() || !self.covers(path) {
            return;
        }
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .calls
            .insert(path.to_owned(), (key, text, evidence));
        self.queue();
    }

    fn diagnostics_enabled(&self, overlay: u64) -> bool {
        self.target.enabled() && self.diagnostics_overlay == Some(overlay)
    }

    fn get_diagnostics(
        &self,
        path: &str,
        key: u128,
        len: usize,
    ) -> Option<Arc<CompilerDiagnostics>> {
        if !self.covers(path) {
            return None;
        }
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.decode();
        if let Some((pending, _, findings)) = state.diagnostics.get(path)
            && *pending == key
        {
            return Some(Arc::clone(findings));
        }
        let row = state
            .saved
            .diagnostics
            .get(path)
            .filter(|row| row.input == key)?;
        let (checks, optimisations) = persistence::decode_compiler_diagnostics(&row.facts, len)?;
        Some(Arc::new(CompilerDiagnostics {
            checks,
            optimisations,
        }))
    }

    fn record_diagnostics(
        &self,
        path: &str,
        key: u128,
        text: u128,
        findings: Arc<CompilerDiagnostics>,
    ) {
        if !self.covers(path) {
            return;
        }
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .diagnostics
            .insert(path.to_owned(), (key, text, findings));
        self.queue();
    }
}

impl EvidenceCache {
    fn queue(&self) {
        let mut job = Job::new(Arc::clone(&self.target));
        let state = Arc::clone(&self.state);
        let source = Arc::clone(&self.source);
        job.artifacts.insert(
            KEY,
            PendingArtifact::Deferred(Box::new(move || encode_updates(&state, source.as_ref()))),
        );
        let _runtime = self.runtime.enter();
        self.writer.enqueue(job, &self.client);
    }
}

fn encode_updates(state: &Mutex<State>, source: &dyn SourceStore) -> Option<Vec<u8>> {
    let (calls, diagnostics) = {
        let mut state = state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (
            std::mem::take(&mut state.calls),
            std::mem::take(&mut state.diagnostics),
        )
    };
    let calls = verify_disk(calls, source, |facts| Some(facts));
    let diagnostics = verify_disk(diagnostics, source, |findings| {
        persistence::encode_compiler_diagnostics(findings.checks, findings.optimisations)
    });
    if calls.is_empty() && diagnostics.is_empty() {
        return None;
    }
    let mut state = state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    state.decode();
    merge_rows(&mut state.saved.calls, calls);
    merge_rows(&mut state.saved.diagnostics, diagnostics);
    serde_json::to_vec(&state.saved).ok()
}

fn merge_rows<T>(saved: &mut Rows<T>, new: Rows<T>) {
    saved.extend(new);
    while saved.len() > MAX_ROWS {
        saved.pop_first();
    }
}

fn verify_disk<T: Clone, Output>(
    pending: Pending<T>,
    source: &dyn SourceStore,
    encode: impl Fn(T) -> Option<Output>,
) -> Rows<Output> {
    pending
        .into_iter()
        .filter_map(|(path, (input, expected, facts))| {
            let (raw, _) = source.read_source(Path::new(&path)).ok()?;
            let text = tcl_lexer::normalise_lone_cr(&raw);
            if persistence::digest(text.as_bytes()) != expected {
                return None;
            }
            let facts = encode(Arc::unwrap_or_clone(facts))?;
            Some((path, Row { input, facts }))
        })
        .collect()
}
