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

//! Package advertisements and preference rules from retained source facts.

use std::path::PathBuf;

use tcl_dialect::PackagePrefer;
use tcl_lexer::{LexerConfig, Token};
use tcl_registry::facts::FactView;

pub mod reachability;
mod registration;

/// The `package prefer` mode in force at `at` in `analysis` — the
/// interpreter-global selection rule `PackageResolver::resolve_require`
/// needs.
///
/// `package prefer` is a monotone latch: it starts at `default`, a
/// `package prefer latest` raises it, and
/// nothing lowers it again (`package prefer stable` afterwards is silently
/// ineffective — transcript on
/// [`tcl_model::declaration_records::SignaturePackagePrefer`]). So the
/// whole state is "has a raise already run at this point", and the answer
/// needs no fold over an ordered log — just one existence test.
///
/// Ordering is [`tcl_diagnostics::analyser::indirection::in_effect`], the rule
/// every other "had this statement already run?" question in the resolver
/// family uses: a top-level raise counts for a `package require` written
/// anywhere in a proc body of the same file (the file loads before any body
/// runs), while a raise inside a body does not reach back to a top-level
/// require.
///
/// A **conditional** raise (inside `if` / `catch` / `try`) is ignored — it may
/// not run, and flipping the selection rule would move go-to-definition onto a
/// different release of the package.  That abstention is toward `default`.
///
/// # What `default` carries
///
/// The interpreter's own starting mode is not always `stable`:
/// `TCL_PKG_PREFER_LATEST` in the environment makes it `latest`, and on 9.0+
/// so does running an unstable build of Tcl itself (the registry's `prefer`
/// subcommand detail documents both).  Neither is a fact about the source
/// tree, so it is a caller-supplied input rather than an inference —
/// [`PackagePrefer::Stable`] unless the workspace says otherwise.
///
/// It is also where a raise in **another document** arrives.  The state is
/// interpreter-global, so a `package prefer latest` in a file that runs first
/// really does change this file's answer; along the `source` graph "runs
/// first" is a static fact, and
/// `WorkspaceIndex::source_ancestor_prefers_latest`
/// answers it.  A raise reaching this file some *other* way (a load order no
/// `source` edge records) is still unseen — the abstention the import family
/// records for every cross-file event
/// (`docs/design/analysis/import-order-source-graph.md`).
#[must_use]
pub fn package_prefer_at(
    analysis: &tcl_diagnostics::analyser::AnalysisResult,
    at: u32,
    default: PackagePrefer,
) -> PackagePrefer {
    // Monotone latch: once raised, nothing lowers it, so an inherited
    // `latest` default is the answer whatever this document writes.
    if default == PackagePrefer::Latest {
        return PackagePrefer::Latest;
    }
    let raised = analysis.package_prefer_latest.iter().any(|p| {
        !p.conditional
            && tcl_diagnostics::analyser::indirection::in_effect(analysis, p.range.start(), at)
    });
    if raised {
        PackagePrefer::Latest
    } else {
        default
    }
}

/// Package candidate discovered in an index or an advertised module file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageInfo {
    /// Package name (the `NAME` in `package ifneeded NAME VERSION …`).
    pub name: String,
    /// Declared version.
    pub version: String,
    /// Candidate Tcl implementation files suggested by the deferred script
    /// or its directory. This is source advice, not evidence that a loader ran
    /// or that a file was sourced. Original providers expose each candidate
    /// provenance through `OriginalPackageInfo::file_candidates`.
    ///
    /// **Empty** means "declared, but its command set is not statically
    /// enumerable" — a binary-only C extension whose `ifneeded` body just
    /// `load`s a shared object, with no companion `.tcl` in its directory.
    /// The package genuinely exists (`PackageResolver::provides` answers
    /// `true`, so a `package require` of it is not an unknown package), but
    /// nothing can be said about which commands it installs, so a consumer
    /// must neither claim its commands are missing nor claim they exist.
    pub source_files: Vec<PathBuf>,
    /// The `pkgIndex.tcl` or `.tm` file that advertised this package.
    pub pkg_index_path: PathBuf,
    /// What must hold for the interpreter to reach this declaration at all —
    /// empty for the ordinary unguarded index file.  See
    /// [`reachability`] for the guard shapes modelled.
    pub conditions: reachability::Conditions,
}

/// How a package was declared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageOrigin {
    /// A `package ifneeded` in a `pkgIndex.tcl`.
    PkgIndex,
    /// A Tcl module, `NAME-VERSION.tm`, which is its own implementation.
    Module,
}

impl PackageOrigin {
    /// The origin's name as the issue-report bundle spells it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::PkgIndex => "pkgIndex",
            Self::Module => "module",
        }
    }
}

impl PackageInfo {
    /// How the package was declared: a module advertises itself.
    #[must_use]
    pub fn origin(&self) -> PackageOrigin {
        if self
            .pkg_index_path
            .extension()
            .is_some_and(|ext| ext == "tm")
        {
            PackageOrigin::Module
        } else {
            PackageOrigin::PkgIndex
        }
    }

    /// Whether a Tcl release running this index registers the declaration.
    ///
    /// `target` is the release the workspace targets; `None` (an unversioned
    /// `tcl` dialect, or a non-Tcl one) leaves every version guard undecided,
    /// so a guarded entry reports [`reachability::Availability::Conditional`]
    /// rather than being guessed either way.
    #[must_use]
    pub fn availability(
        &self,
        target: Option<tcl_dialect::TclVersion>,
    ) -> reachability::Availability {
        self.conditions.availability(target)
    }
}

type AdvertisementVisitor<'a> = dyn FnMut(reachability::Reached<'_>, &str, &str, &[Token]) + 'a;

/// Discover source-owned literal advertisements under the supplied loader
/// registry and grammar. Each callback receives the registration's source
/// geometry and body tokens, independently of later loader execution.
pub fn scan_advertisements(
    content: &str,
    registry: FactView<'_>,
    config: LexerConfig,
    visit: &mut AdvertisementVisitor<'_>,
) {
    reachability::scan_selected_registrations(content, registry, config, &mut |selected| {
        let advertisement = selected.registration;
        let reached = selected.reached;
        let Some((name, version, body)) = registration::Registration::advertisement(
            &advertisement,
            reached.text,
            reached.words,
            registry,
            config,
        ) else {
            return;
        };
        if let Some(body) = reached.words.get(body) {
            visit(reached, name, version, body);
        }
    });
}

fn walk_command_words_with_config(
    text: &str,
    config: tcl_lexer::LexerConfig,
) -> Vec<Vec<Vec<Token>>> {
    let Ok(script) = tcl_source::segment::segment_script_image_with_offset_and_config(
        &tcl_lexer::SourceImage::document(text),
        0,
        config,
    ) else {
        return Vec::new();
    };
    script
        .commands
        .into_iter()
        .map(|command| {
            command
                .word_fragments
                .into_iter()
                .map(|word| word.into_iter().map(|fragment| fragment.token).collect())
                .collect()
        })
        .collect()
}
