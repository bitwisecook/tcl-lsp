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
//! against its signature, and an instance of a class another file creates
//! is checked against that class's methods. The members are the inputs plus
//! every file a literal `source` among them reaches, followed transitively;
//! a file reached only through `source` is analysed for what it defines but
//! not reported on.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use tcl_cli_support::InputDocument;
use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_compiler::auto_path_eval::PathConstantWrite;
use tcl_dialect::DialectProfile;
use tcl_lsp_core::cross_file_calls::WorkspaceView;
use tcl_lsp_core::source_graph::resolve_source_target;
use tcl_lsp_core::workspace_index::WorkspaceIndex;

/// How many files `source` may pull in beyond the inputs: a bound on a
/// runaway graph, far above any real program's.
const MAX_SOURCED_FILES: usize = 4096;

/// The inputs' workspace and each input's key in it.
pub struct DiagWorkspace {
    index: WorkspaceIndex,
    keys: Vec<String>,
}

impl DiagWorkspace {
    /// The workspace over `documents` and the files their literal `source`
    /// commands reach, or `None` when that is a single document: one file is
    /// not a project, and its verdicts stay the per-file ones.
    pub fn build(
        documents: &[InputDocument],
        explicit: Option<&'static DialectProfile>,
    ) -> Option<Self> {
        let mut index = WorkspaceIndex::new();
        index.set_source_resolver(resolve_source_edge, fold_document_constants);
        let mut keys = Vec::with_capacity(documents.len());
        let mut seen: HashSet<String> = HashSet::new();
        let mut queue: VecDeque<(PathBuf, &'static DialectProfile)> = VecDeque::new();
        for document in documents {
            let dialect = document.effective_dialect(explicit);
            let key = document_key(document);
            let analysis = analyse(&document.analysis_source(), &key, dialect);
            queue_sources(document.path.as_deref(), &analysis, dialect, &mut queue);
            index.add_document(&key, &analysis);
            seen.insert(key.clone());
            keys.push(key);
        }
        let mut followed = 0usize;
        while let Some((path, dialect)) = queue.pop_front() {
            let key = path.display().to_string();
            if followed >= MAX_SOURCED_FILES || !seen.insert(key.clone()) {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            followed += 1;
            let (text, _) = tcl_lsp_core::source_decode::decode_source(&bytes);
            let analysis = analyse(&tcl_lexer::normalise_lone_cr(&text), &key, dialect);
            queue_sources(Some(&path), &analysis, dialect, &mut queue);
            index.add_document(&key, &analysis);
        }
        (seen.len() > 1).then_some(Self { index, keys })
    }

    /// The view of input `i` (in the order [`Self::build`] was given).
    pub fn view(&self, i: usize) -> Option<WorkspaceView<'_>> {
        self.keys.get(i).map(|uri| WorkspaceView {
            index: &self.index,
            uri,
        })
    }
}

/// A document's key: its path, as `source` targets resolve to, else its label.
fn document_key(document: &InputDocument) -> String {
    document
        .path
        .as_deref()
        .map_or_else(|| document.label.clone(), |p| p.display().to_string())
}

/// The analysis a member is indexed from: the same analyser the report runs,
/// with no cross-file view of its own.
fn analyse(source: &str, key: &str, dialect: &'static DialectProfile) -> AnalysisResult {
    Analyser::new()
        .with_file_path(Some(key.to_owned()))
        .with_pack_overlay(tcl_cli_support::spec_pack_key(dialect.name))
        .analyse(source, dialect.name)
}

/// Queue the existing files `analysis`'s literal `source` commands name.
fn queue_sources(
    parent: Option<&Path>,
    analysis: &AnalysisResult,
    dialect: &'static DialectProfile,
    queue: &mut VecDeque<(PathBuf, &'static DialectProfile)>,
) {
    let Some(parent) = parent else {
        return;
    };
    for target in analysis.source_targets.iter().filter(|t| t.is_literal) {
        let child = existing_path(&resolve_source_target(parent, &target.raw_path));
        if child.is_file() {
            queue.push_back((child, dialect));
        }
    }
}

/// `path` canonicalised when it exists, so it keys as an input does.
fn existing_path(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The index's `source`-edge resolver over path keys: a literal path
/// resolves against its parent's directory; a computed one only when it
/// folds statically (`[file join [file dirname [info script]] x.tcl]`).
fn resolve_source_edge(
    parent: &str,
    raw_path: &str,
    is_literal: bool,
    raw_constants: &[PathConstantWrite],
    imported: &HashMap<String, String>,
) -> Option<String> {
    let parent_path = Path::new(parent);
    let target = if is_literal {
        raw_path.to_owned()
    } else {
        let constants = fold_document_constants(parent, raw_constants, imported);
        tcl_compiler::auto_path_eval::evaluate_auto_path_expr_with_constants(
            raw_path,
            Some(parent),
            &constants,
            None,
        )?
    };
    let child = existing_path(&resolve_source_target(parent_path, &target));
    Some(child.display().to_string())
}

/// The index's constant folder over path keys.
fn fold_document_constants(
    parent: &str,
    writes: &[PathConstantWrite],
    imported: &HashMap<String, String>,
) -> HashMap<String, String> {
    tcl_compiler::auto_path_eval::fold_constant_assignments_with_imports(
        writes,
        Some(parent),
        imported,
        None,
    )
}
