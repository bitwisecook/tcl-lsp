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

//! The workspace `tcl diag` builds around its inputs (#2613).
//!
//! `tcl diag app.tcl lib.tcl`, or `tcl diag app.tcl` where `app.tcl` says
//! `source lib.tcl`, is one program, as the editor's workspace is: a proc or
//! class one file defines is known in the other, a call to it is checked
//! against its signature, and an instance of a class another file creates is
//! checked against that class's methods. The members are the inputs plus every
//! file a statically resolved `source` reaches, followed transitively; a file
//! reached only through `source` is analysed for what it defines but not
//! reported on.

use std::collections::{HashMap, HashSet};
use std::str::FromStr as _;
use std::sync::Arc;

use tcl_binding::declarations::WorkspaceClassDefs;
use tcl_cli_support::{InputDocument, registry_for_dialect};
use tcl_diagnostics::analyser::{AnalysisResult, Diagnostic};
use tcl_dialect::DialectProfile;
use tcl_ide_workspace::workspace_index::WorkspaceIndex;
use tcl_lsp_diagnostics::command_refinement::{
    extend_with_cross_file_arity, refine_workspace_index_w123,
};
use tcl_lsp_documents::path_admission::canonical_file_uri;
use tcl_lsp_session::document_path::DocumentPath as _;
use tcl_lsp_workspace::command_resolution::settle_cross_file_calls;
use tcl_lsp_workspace::source_graph::new_workspace_index;

/// How many files `source` may pull in beyond the inputs: a bound on a
/// runaway graph, far above any real program's.
const MAX_SOURCED_FILES: usize = 4096;

/// The inputs' workspace and each input's key in it.
pub struct DiagWorkspace {
    index: WorkspaceIndex,
    keys: Vec<String>,
}

impl DiagWorkspace {
    /// The workspace over a lone input and its statically resolved source
    /// targets, or `None` when there are none.
    pub fn around(
        document: &InputDocument,
        dialect: &'static DialectProfile,
        analysis: &AnalysisResult,
    ) -> Option<Self> {
        if !document.source.contains("source") {
            return None;
        }
        let key = document_key(document, 0);
        let mut index = new_workspace_index();
        index.add_document(&key, analysis);
        let mut dialects = HashMap::from([(key.clone(), dialect)]);
        follow_sources(&mut index, &mut dialects);
        (dialects.len() > 1).then(|| Self {
            index,
            keys: vec![key],
        })
    }

    /// The workspace over several inputs and their statically resolved source
    /// targets.
    pub fn build(
        documents: &[InputDocument],
        profiles: &[&'static DialectProfile],
    ) -> Option<Self> {
        let mut index = new_workspace_index();
        let mut dialects = HashMap::new();
        let mut keys = Vec::with_capacity(documents.len());
        for (i, (document, &dialect)) in documents.iter().zip(profiles).enumerate() {
            let key = document_key(document, i);
            let path = document.path.as_deref().and_then(|path| path.to_str());
            index.add_document(&key, &analyse(&document.analysis_source(), path, dialect));
            dialects.insert(key.clone(), dialect);
            keys.push(key);
        }
        follow_sources(&mut index, &mut dialects);
        (dialects.len() > 1).then_some(Self { index, keys })
    }

    /// The classes other members write that input `i` can meet.
    pub fn class_defs(&self, i: usize) -> Option<Arc<WorkspaceClassDefs>> {
        self.index
            .foreign_class_lookup()
            .defs_for(self.keys.get(i)?)
            .map(Arc::new)
    }

    /// Input `i`'s findings settled against the other members' commands.
    pub fn refine(
        &self,
        i: usize,
        dialect: &DialectProfile,
        source: &str,
        analysis: &AnalysisResult,
        diagnostics: Vec<Diagnostic>,
        is_disabled: impl Fn(&str) -> bool,
    ) -> Vec<Diagnostic> {
        let Some(key) = self.keys.get(i) else {
            return diagnostics;
        };
        let registry = registry_for_dialect(dialect.name);
        let calls = settle_cross_file_calls(&self.index, analysis, &registry, key);
        let mut out = refine_workspace_index_w123(diagnostics, &calls);
        extend_with_cross_file_arity(&mut out, source, analysis, &calls, is_disabled);
        out
    }
}

/// The key of input `i`: its file, or its place when it has none.
fn document_key(document: &InputDocument, i: usize) -> String {
    document
        .path
        .as_deref()
        .and_then(|path| canonical_file_uri(std::fs::canonicalize(path).ok()?))
        .map_or_else(|| format!("inline:{i}"), |uri| uri.as_str().to_owned())
}

/// The report's analyser and dialect, with no cross-file view of its own.
fn analyse(source: &str, path: Option<&str>, dialect: &'static DialectProfile) -> AnalysisResult {
    tcl_irules::analyser()
        .with_file_path(path.map(str::to_owned))
        .with_pack_overlay(tcl_cli_support::spec_pack_key(dialect.name))
        .analyse(source, dialect.name)
}

/// Index source targets in batches, so each round sees the constant facts of
/// all newly found documents.
fn follow_sources(
    index: &mut WorkspaceIndex,
    dialects: &mut HashMap<String, &'static DialectProfile>,
) {
    let limit = dialects.len() + MAX_SOURCED_FILES;
    let mut attempted = HashSet::new();
    loop {
        let targets: Vec<_> = index
            .resolved_source_edges()
            .into_iter()
            .filter(|edge| {
                !dialects.contains_key(&edge.child) && attempted.insert(edge.child.clone())
            })
            .filter_map(|edge| Some((*dialects.get(&edge.parent)?, edge.child)))
            .collect();
        if targets.is_empty() {
            return;
        }
        for (dialect, child) in targets {
            if dialects.len() == limit {
                return;
            }
            if add_sourced_document(index, &child, dialect) {
                dialects.insert(child, dialect);
            }
        }
    }
}

fn add_sourced_document(
    index: &mut WorkspaceIndex,
    child: &str,
    dialect: &'static DialectProfile,
) -> bool {
    let path = ls_types::Uri::from_str(child)
        .ok()
        .and_then(|uri| uri.document_path().map(std::borrow::Cow::into_owned));
    let Some(path) = path.filter(|path| path.is_file()) else {
        return false;
    };
    let Ok(bytes) = std::fs::read(&path) else {
        return false;
    };
    let (text, _) = tcl_source_store::source_decode::decode_source(&bytes);
    let text = tcl_lexer::normalise_lone_cr(&text);
    index.add_document(child, &analyse(&text, path.to_str(), dialect));
    true
}
