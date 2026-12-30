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
//! every file a statically resolved `source` reaches, followed transitively;
//! a file reached only through `source` is analysed for what it defines but
//! not reported on.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use tcl_cli_support::{InputDocument, registry_for_dialect};
use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_compiler::auto_path_eval::PathConstantWrite;
use tcl_compiler::command_binding::{SourceBindingFiles, closed_source_entry_peer};
use tcl_dialect::{DeclaredEncoding, DialectProfile};
use tcl_lsp_core::bigip::is_bigip_dialect;
use tcl_lsp_core::cross_file_calls::WorkspaceView;
use tcl_lsp_core::registry_with_imports;
use tcl_lsp_core::source_decode::read_source_file;
use tcl_lsp_core::source_graph::resolve_analysed_source_target;
use tcl_lsp_core::workspace_index::WorkspaceIndex;

use crate::parallel::in_parallel;

/// How many files `source` may pull in beyond the inputs: a bound on a
/// runaway graph, far above any real program's.
const MAX_SOURCED_FILES: usize = 4096;

/// The inputs' workspace and each input's key in it.
pub struct DiagWorkspace {
    index: WorkspaceIndex,
    keys: Vec<Option<String>>,
    source_binding_files: HashMap<String, SourceBindingFiles>,
}

impl DiagWorkspace {
    /// The workspace over the inputs and their statically resolved source
    /// targets, or `None` when there is only one document. `sole` is the
    /// analysis of the only input when the caller already has it; where a loaded
    /// file imports commands into that input, the caller analyses it again and
    /// gives the result to [`Self::replace_sole`].
    pub fn build(
        documents: &[InputDocument],
        profiles: &[&'static DialectProfile],
        sole: Option<&AnalysisResult>,
    ) -> anyhow::Result<Option<Self>> {
        debug_assert!(sole.is_none() || documents.len() == 1);
        // One invocation declares one encoding.
        let encoding = documents
            .first()
            .and_then(|document| document.decode.declared);
        let mut index = WorkspaceIndex::new();
        index.set_source_resolver(resolve_source_edge, fold_document_constants);
        index.set_source_entry_path(source_entry_path);
        let inputs: Vec<_> = documents.iter().zip(profiles.iter().copied()).collect();
        let read = in_parallel(&inputs, |(document, dialect)| {
            (sole.is_none() && !is_bigip_dialect(dialect.name)).then(|| {
                let file_path = document.path.as_deref().and_then(Path::to_str);
                analyse(&document.analysis_source(), file_path, dialect, encoding)
            })
        })?;
        let mut keys = Vec::with_capacity(documents.len());
        let mut dialects = HashMap::new();
        for (i, ((document, dialect), own)) in inputs.iter().zip(&read).enumerate() {
            let Some(analysis) = sole.or(own.as_ref()) else {
                keys.push(None);
                continue;
            };
            let key = document_key(document, i);
            index.add_document(&key, analysis);
            dialects.insert(key.clone(), *dialect);
            keys.push(Some(key));
        }
        follow_sources(&mut index, &mut dialects, encoding);
        let texts = (keys.iter().zip(documents))
            .filter_map(|(key, document)| Some((key.as_deref()?, document)))
            .collect();
        let left = sole.and(keys.first()).and_then(Option::as_deref);
        read_with_imports(&mut index, &texts, &dialects, encoding, left);
        Ok((dialects.len() > 1).then(|| {
            let source_binding_files = if keys.iter().all(Option::is_some) {
                source_binding_files(&index, &dialects, encoding)
            } else {
                HashMap::new()
            };
            Self {
                index,
                keys,
                source_binding_files,
            }
        }))
    }

    /// Index the only input from `analysis`.
    pub fn replace_sole(&mut self, analysis: &AnalysisResult) {
        if let [Some(key)] = self.keys.as_slice() {
            self.index.replace_document(key, analysis);
        }
    }

    /// The view of input `i` (in the order [`Self::build`] was given).
    pub fn view(&self, i: usize) -> Option<WorkspaceView<'_>> {
        self.keys.get(i)?.as_deref().map(|uri| WorkspaceView {
            index: &self.index,
            uri,
            source_binding_files: self.source_binding_files.get(uri),
        })
    }
}

/// Analyse again each document whose loaded files import commands: what a
/// `test` body there calls was not read as script before. `left` is left to
/// the caller.
fn read_with_imports(
    index: &mut WorkspaceIndex,
    inputs: &HashMap<&str, &InputDocument>,
    dialects: &HashMap<String, &'static DialectProfile>,
    encoding: Option<DeclaredEncoding>,
    left: Option<&str>,
) {
    let importers: Vec<_> = (dialects.iter())
        .filter(|(key, _)| left != Some(key.as_str()))
        .filter_map(|(key, dialect)| {
            let registry = registry_for_dialect(dialect.name);
            let imports = index.loaded_imports(key, &registry);
            (!imports.is_empty()).then(|| {
                (
                    key,
                    *dialect,
                    registry_with_imports(&registry, dialect.name, &imports),
                )
            })
        })
        .collect();
    for (key, dialect, registry) in importers {
        let text = match inputs.get(key.as_str()) {
            Some(document) => document.analysis_source(),
            None => match read_source_file(Path::new(key), encoding) {
                Ok((text, _)) => tcl_lexer::normalise_lone_cr(&text).into_owned().into(),
                Err(_) => continue,
            },
        };
        let overlay = registry.overlay_generation().unwrap_or(0);
        let analysis = analyse_with(&text, Some(key), dialect, encoding, overlay);
        index.replace_document(key, &analysis);
    }
}

/// Read an exact absolute dependency of a closed workspace entry. Unlike
/// discovery, this proof cannot replace Tcl's runtime working directory
/// with the parent's directory or simplify a spelling across symlinks.
fn source_binding_files(
    index: &WorkspaceIndex,
    dialects: &HashMap<String, &'static DialectProfile>,
    encoding: Option<DeclaredEncoding>,
) -> HashMap<String, SourceBindingFiles> {
    index
        .sources()
        .filter(|source| source.is_literal)
        .filter_map(|source| {
            let dependency =
                closed_source_entry_peer(source.uri.as_str(), dialects.keys().map(String::as_str))?;
            let path = Path::new(dependency);
            if source.raw_path != dependency || !path.is_absolute() || !path.is_file() {
                return None;
            }
            let (text, decode) = read_source_file(path, encoding).ok()?;
            if decode.first_error.is_some() {
                return None;
            }
            Some((
                source.uri.clone(),
                SourceBindingFiles::from([(dependency.to_owned(), text)]),
            ))
        })
        .collect()
}

/// Pathless inputs use private keys outside the absolute filesystem paths.
fn document_key(document: &InputDocument, i: usize) -> String {
    document
        .path
        .as_deref()
        .map_or_else(|| format!("inline:{i}"), |p| p.display().to_string())
}

/// The report's analyser and dialect, with no cross-file view of its own.
fn analyse(
    source: &str,
    path: Option<&str>,
    dialect: &'static DialectProfile,
    encoding: Option<DeclaredEncoding>,
) -> AnalysisResult {
    let packs = tcl_cli_support::spec_pack_key(dialect.name);
    analyse_with(source, path, dialect, encoding, packs)
}

fn analyse_with(
    source: &str,
    path: Option<&str>,
    dialect: &'static DialectProfile,
    encoding: Option<DeclaredEncoding>,
    overlay: u64,
) -> AnalysisResult {
    Analyser::new()
        .with_source_encoding(encoding)
        .with_file_path(path.map(str::to_owned))
        .with_pack_overlay(overlay)
        .analyse(source, dialect.name)
}

/// Index source targets in batches so each round sees the constant facts
/// from all newly found documents.
fn follow_sources(
    index: &mut WorkspaceIndex,
    dialects: &mut HashMap<String, &'static DialectProfile>,
    encoding: Option<DeclaredEncoding>,
) {
    let limit = dialects.len() + MAX_SOURCED_FILES;
    let mut attempted = HashSet::new();
    while dialects.len() < limit {
        let targets: Vec<_> = index
            .resolved_sources()
            .filter(|(_, child)| !dialects.contains_key(child) && attempted.insert(child.clone()))
            .map(|(source, child)| (dialects[&source.uri], child))
            .collect();
        let seen = dialects.len();
        for (dialect, child) in targets {
            if add_sourced_document(index, &child, dialect, encoding) {
                dialects.insert(child, dialect);
                if dialects.len() == limit {
                    break;
                }
            }
        }
        if dialects.len() == seen {
            break;
        }
    }
}

fn add_sourced_document(
    index: &mut WorkspaceIndex,
    child: &str,
    dialect: &'static DialectProfile,
    encoding: Option<DeclaredEncoding>,
) -> bool {
    let path = Path::new(child);
    if !path.is_file() {
        return false;
    }
    let Ok((text, _)) = read_source_file(path, encoding) else {
        return false;
    };
    let analysis = analyse(
        &tcl_lexer::normalise_lone_cr(&text),
        Some(child),
        dialect,
        encoding,
    );
    index.add_document(child, &analysis);
    true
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
    before: Option<u32>,
) -> Option<String> {
    let parent_path = Path::new(parent);
    if !parent_path.is_absolute() {
        return None;
    }
    let child = resolve_analysed_source_target(
        parent_path,
        raw_path,
        is_literal,
        raw_constants,
        imported,
        before,
    )?;
    Some(existing_path(&child).display().to_string())
}

fn source_entry_path(key: &str) -> Option<String> {
    Path::new(key).is_absolute().then(|| key.to_owned())
}

/// The index's constant folder over path keys.
fn fold_document_constants(
    parent: &str,
    writes: &[PathConstantWrite],
    imported: &HashMap<String, String>,
) -> HashMap<String, String> {
    tcl_compiler::auto_path_eval::fold_constant_assignments_with_imports(
        writes,
        Path::new(parent).is_absolute().then_some(parent),
        imported,
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lone input is indexed from the caller's analysis, not analysed again
    /// (#2961): the file it names comes from the analysis handed in, which
    /// here is of a different text.
    #[test]
    fn a_sole_input_is_read_from_the_analysis_the_caller_has() {
        let dir = std::env::temp_dir().join(format!("tcl-diag-sole-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temporary directory");
        let library = dir.join("lib.tcl");
        std::fs::write(&library, "proc helper {} {}\n").expect("library");
        let main = dir.join("main.tcl");
        let document = InputDocument {
            label: "main.tcl".to_owned(),
            source: "set x 1\n".to_owned(),
            path: Some(main.clone()),
            decode: tcl_lsp_core::source_decode::DecodeReport::default(),
        };
        let profile = tcl_cli_support::environment::profile_for_dialect("tcl8.6");
        let sourcing = analyse("source lib.tcl\n", main.to_str(), profile, None);
        let documents = std::slice::from_ref(&document);
        let build = |sole| DiagWorkspace::build(documents, &[profile], sole).expect("threads");
        assert!(build(None).is_none());
        assert!(build(Some(&sourcing)).is_some());

        // Nor when the file gives it commands: that is the caller's to do.
        std::fs::write(
            &library,
            "package require tcltest\nnamespace import ::tcltest::*\n",
        )
        .expect("library");
        let sourcing = analyse(
            "source lib.tcl\nproc mine {} {}\n",
            main.to_str(),
            profile,
            None,
        );
        let workspace = build(Some(&sourcing)).expect("a sourced file");
        let view = workspace.view(0).expect("the input");
        let imports = (view.index)
            .loaded_imports(view.uri, &registry_for_dialect(profile.name))
            .len();
        assert!(imports > 0);
        assert!(view.index.command_names().contains("mine"));
        std::fs::remove_dir_all(&dir).expect("temporary directory");
    }

    #[test]
    fn pathless_inputs_have_no_source_edges() {
        let documents = [
            InputDocument {
                label: "<inline:1>".to_owned(),
                source: "proc helper {} {}".to_owned(),
                path: None,
                decode: tcl_lsp_core::source_decode::DecodeReport::default(),
            },
            InputDocument {
                label: "<inline:2>".to_owned(),
                source: "source {<inline:1>}".to_owned(),
                path: None,
                decode: tcl_lsp_core::source_decode::DecodeReport::default(),
            },
        ];
        let profile = tcl_cli_support::environment::profile_for_dialect("tcl8.6");
        let workspace = DiagWorkspace::build(&documents, &[profile, profile], None)
            .expect("threads")
            .expect("two inputs");
        assert!(
            resolve_source_edge(
                workspace.keys[1].as_deref().unwrap(),
                "<inline:1>",
                true,
                &[],
                &HashMap::new(),
                None
            )
            .is_none()
        );
    }
}
