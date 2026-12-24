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

//! The package resolver and the `auto_path` it searches.

use std::path::PathBuf;

use ls_types::Uri;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_workspace::tcl_install as core_tcl_install;
use tcl_lsp_session::document_path::DocumentPath as _;
use tcl_lsp_session::workspace_state::PackageResolver;
use tcl_session::config_ini;
use tcl_source_store::SourceStore;

use crate::workspace_scan_trace;

/// Build the package database (`pkgIndex.tcl` / `tclIndex`) the W120 refinement
/// consults: the workspace trees (recursive — an IDE nests packages
/// arbitrarily) plus the resolved `auto_path` ([`effective_auto_path`]) scanned
/// with C Tcl's immediate-subdir rule. Pure filesystem work, so it runs on the
/// scan worker.
#[must_use]
pub fn build_package_resolver(
    store: &dyn SourceStore,
    roots: &[PathBuf],
    editor_library_paths: &[String],
    discovered: &[core_tcl_install::TclInstallation],
    dir_cap: usize,
) -> PackageResolver {
    let mut resolver = PackageResolver::new();
    for release in tcl_dialect::TclVersion::ALL {
        for root in core_tcl_install::module_search_paths(discovered, release) {
            resolver.scan_module_path_in(store, &root, release, dir_cap);
        }
    }
    workspace_scan_trace!("package.auto_path.begin");
    for dir in effective_auto_path(
        store,
        roots,
        editor_library_paths,
        &[],
        core_tcl_install::tcllibpath_dirs(),
    ) {
        workspace_scan_trace!("package.path.begin path={dir:?}");
        resolver.scan_path_in(store, &dir);
        workspace_scan_trace!("package.path.end path={dir:?}");
    }
    resolver.scan_installation_paths_in(
        store,
        &core_tcl_install::installation_index_paths(discovered),
    );
    for root in roots {
        workspace_scan_trace!("package.tree.begin root={root:?} dir_cap={dir_cap}");
        resolver.scan_tree_in(store, root, dir_cap);
        workspace_scan_trace!("package.tree.end root={root:?}");
    }
    resolver
}

/// Cap on how many distinct `auto_path` directories the workspace's own files
/// may contribute to the package database.  Each one costs a
/// [`PackageResolver::scan_path`] (one directory plus its immediate
/// subdirectories, and already-scanned directories are free), so the bound is
/// generous — but a generated file that appends in a loop must not turn the
/// startup scan into an unbounded filesystem walk.
const DOCUMENT_AUTO_PATH_DIR_CAP: usize = 64;

/// Fold the `auto_path` mutations the workspace's own files perform into
/// `resolver`'s search path.
///
/// Real Tcl resolves `package require` against the `auto_path` **as the
/// program builds it**, and the near-universal idiom for a repo-local package
/// is for a script to add its own tree:
///
/// ```tcl
/// lappend auto_path [file dirname [file dirname [info script]]]
/// package require mypix
/// ```
///
/// A resolver seeing only configured roots and `libraryPaths` would answer
/// this *by luck* — a workspace root enclosing the package directory gets
/// swept up by [`PackageResolver::scan_tree`]'s blunt recursive descent — and
/// fail outright when it does not (opening just `examples/`, or a single
/// file): go-to-definition and hover on a command the package provides
/// answered nothing, though tclsh resolves it deterministically.
///
/// Only **statically resolvable** entries contribute:
/// [`tcl_diagnostics::auto_path_eval::evaluate_auto_path_expr`] folds literals,
/// `~`, `[info script]`, `[file dirname …]`, and `[file join …]` — the exact
/// evaluator the `source`-graph tier (`resolve_source_edge`) already trusts —
/// and returns `None` for anything else, including any `$var`.  A dynamic
/// mutation therefore adds nothing here; it stays handled the established way,
/// by [`AnalysisResult::has_dynamic_providers`] widening the document's
/// command availability to conditional so the unknown-command pass abstains
/// rather than guessing.
///
/// Cost is one pass over the already-computed per-file analyses, bounded by
/// [`DOCUMENT_AUTO_PATH_DIR_CAP`] directories; it runs once per workspace
/// scan, never per request.
#[must_use]
pub fn extend_resolver_with_document_auto_paths(
    store: &dyn SourceStore,
    mut resolver: PackageResolver,
    analysed: &[&(Uri, String, String, AnalysisResult)],
) -> PackageResolver {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for (uri, _, _, analysis) in analysed {
        for dir in document_auto_path_dirs(uri, analysis) {
            if dirs.len() >= DOCUMENT_AUTO_PATH_DIR_CAP {
                break;
            }
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    for dir in &dirs {
        resolver.scan_path_in(store, dir);
    }
    let mut module_roots = 0;
    for (uri, source, _, analysis) in analysed {
        let Some((release, roots)) = document_module_paths(uri, source, analysis) else {
            continue;
        };
        for root in roots
            .into_iter()
            .take(DOCUMENT_AUTO_PATH_DIR_CAP - module_roots)
        {
            resolver.prepend_module_path_in(store, &root, release, 256);
            module_roots += 1;
        }
        if module_roots == DOCUMENT_AUTO_PATH_DIR_CAP {
            break;
        }
    }
    resolver
}

/// Retained top-level module-path additions contribute candidate roots.
/// Dynamic operands provide no path, and another command with the same
/// spelling cannot supply the Registry's selected operation.
#[must_use]
pub fn document_module_paths(
    uri: &Uri,
    source: &str,
    analysis: &AnalysisResult,
) -> Option<(tcl_dialect::TclVersion, Vec<PathBuf>)> {
    use tcl_binding::registry_invocation::source_structure::source_registry_words;
    use tcl_diagnostics::auto_path_eval;
    use tcl_registry::hooks::AnalyserHookId;

    let file = uri.document_path()?;
    let input = analysis.resolved_input.as_ref()?;
    let release = input.analyser_profile().runtime_version()?;
    if release < tcl_dialect::TclVersion::V8_5 {
        return None;
    }
    let config = input.lexer_config();
    let context = input.borrowed_context_registry();
    let constants = auto_path_eval::fold_constant_assignments(
        &analysis.path_constant_assignments,
        file.to_str(),
    );
    let mut roots = Vec::new();
    for command in tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config) {
        let Some(words) = source_registry_words(source, analysis, &command) else {
            continue;
        };
        let Some(Some(first_path)) = words.with_source_schema(context, |schema| {
            let descriptors = schema.authored_source_descriptors();
            if descriptors
                .subcommand
                .and_then(|member| member.analyser_hook)
                == Some(AnalyserHookId::ModulePathAdd)
            {
                Some(1)
            } else if descriptors.command.analyser_hook == Some(AnalyserHookId::ModulePathAdd) {
                Some(0)
            } else {
                None
            }
        }) else {
            continue;
        };
        for argument in first_path..words.arguments().len() {
            let Some(word) = words.original_argument_word(argument) else {
                continue;
            };
            let Some(expression) =
                auto_path_eval::capture_source_path_expression(source, analysis, word)
            else {
                continue;
            };
            let Some(path) = expression.evaluate(file.to_str(), &|name| {
                auto_path_eval::PathConstantLookup::path_constant(
                    &constants.at(word.span().start()),
                    name,
                )
            }) else {
                continue;
            };
            if path.is_empty() {
                continue;
            }
            let root = tcl_binding::project_paths::resolve_source_target(&file, &path);
            if !roots.contains(&root) {
                roots.push(root);
            }
            if roots.len() == DOCUMENT_AUTO_PATH_DIR_CAP {
                return Some((release, roots));
            }
        }
    }
    Some((release, roots))
}

/// Add an open document's own `auto_path` directories to the shared package
/// database. The workspace scan leaves open documents out, so each reader that
/// looks up an open document's commands does this first.
pub async fn fold_document_auto_paths(
    store: &dyn SourceStore,
    resolver: &tokio::sync::RwLock<PackageResolver>,
    uri: &Uri,
    analysis: &AnalysisResult,
) {
    let dirs = document_auto_path_dirs(uri, analysis);
    if dirs.is_empty() {
        return;
    }
    let mut resolver = resolver.write().await;
    for dir in &dirs {
        resolver.scan_path_in(store, dir);
    }
}

/// Candidate package directories under the same actual retained analysis.
/// The selected mutation and genuine whole argument own list parsing:
/// assignment splits the completed value; list append keeps one element.
/// Unknown/foreign source, local receiver ambiguity and unsupported operations
/// contribute no directories. Relative advice is anchored on the explicit
/// document directory, independently of the interpreter's unknown cwd.
#[must_use]
pub fn document_auto_path_dirs(uri: &Uri, analysis: &AnalysisResult) -> Vec<PathBuf> {
    if analysis.auto_path_entries.is_empty() {
        return Vec::new();
    }
    let Some(file_path) = uri.document_path() else {
        return Vec::new();
    };
    // The document's own single-assignment constants, chain-folded, so the
    // corpus idiom `set libDir [file join $dir lib]; lappend auto_path
    // $libDir` contributes its directory instead of nothing.
    let constants = tcl_diagnostics::auto_path_eval::fold_constant_assignments(
        &analysis.path_constant_assignments,
        file_path.to_str(),
    );
    let mut dirs: Vec<PathBuf> = Vec::new();
    for entry in &analysis.auto_path_entries {
        if dirs.len() >= DOCUMENT_AUTO_PATH_DIR_CAP {
            break;
        }
        let Some(expression) =
            tcl_diagnostics::auto_path_eval::capture_source_auto_path_expression(analysis, entry)
        else {
            continue;
        };
        let Some(values) = expression.evaluate(file_path.to_str(), &|name| {
            tcl_diagnostics::auto_path_eval::PathConstantLookup::path_constant(
                &constants.at(entry.range.start()),
                name,
            )
        }) else {
            continue;
        };
        for folded in values {
            if dirs.len() >= DOCUMENT_AUTO_PATH_DIR_CAP {
                break;
            }
            // Anchor a rootless fold on the document's own directory (see
            // this function's doc comment); an already-rooted one passes
            // through unchanged.
            let dir = tcl_binding::project_paths::resolve_source_target(&file_path, &folded);
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    dirs
}

/// The effective `auto_path` for the package database, layering the configured
/// sources plus on-disk discovery (deduped, in priority order):
///
/// 1. `TCLLIBPATH`,
/// 2. editor `tclLsp.libraryPaths`,
/// 3. user config `config.ini` `[global] libraryPaths`,
/// 4. per-workspace `.tcl-lsp.ini` `[project] libraryPaths`,
/// 5. discovered Tcl installations' `auto_path`.
#[must_use]
pub fn effective_auto_path(
    store: &dyn SourceStore,
    roots: &[PathBuf],
    editor_library_paths: &[String],
    discovered: &[core_tcl_install::TclInstallation],
    environment_paths: Vec<PathBuf>,
) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let push = |p: PathBuf, out: &mut Vec<PathBuf>| {
        if !out.contains(&p) {
            out.push(p);
        }
    };
    for p in environment_paths {
        push(p, &mut out);
    }
    for p in editor_library_paths {
        push(PathBuf::from(p), &mut out);
    }
    if let Some(cfg) = config_ini::user_config_path()
        && let Ok(content) = store.read_to_string(&cfg)
    {
        for p in config_ini::library_paths_from_ini(&content, "global") {
            push(PathBuf::from(p), &mut out);
        }
    }
    for root in roots {
        let proj = config_ini::project_config_path(root);
        if let Ok(content) = store.read_to_string(&proj) {
            for p in config_ini::library_paths_from_ini(&content, "project") {
                push(PathBuf::from(p), &mut out);
            }
        }
    }
    for inst in discovered {
        for p in &inst.auto_path {
            push(p.clone(), &mut out);
        }
    }
    out
}
