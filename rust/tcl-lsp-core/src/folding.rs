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

//! Standalone folding compatibility for the current analysis hosts.

use tcl_lexer::LexerConfig;
use tcl_registry::facts::FactView;

pub use tcl_ide_symbols::folding::{
    FoldKind, FoldingRange, folding_ranges_with_analysis, normalise_overlaps,
};

/// Compute folding ranges for a Tcl source document.
///
/// Retains the supplied profile, Registry store and full grammar at explicit
/// analysis ingress, then delegates to [`folding_ranges_with_analysis`].
///
/// `registry` is the [`CommandRegistry`] consulted for body-arg
/// roles. The caller owns the registry — typically the LSP server's
/// `Backend` builds and dialect-loads it once per session, and the
/// `PyO3` binding caches a default instance — so this function never
/// rebuilds it. The supplied `dialect` enters the analyser together with
/// this actual store and its complete lexer configuration.
///
/// Overlap normalisation runs as a post-pass via
/// [`normalise_overlaps`] so the returned vector is always disjoint or
/// properly nested — VS Code's folding tree-builder rejects
/// partially overlapping siblings, and the Rust LSP server consumes
/// this output directly.  The pass is idempotent.
#[must_use]
pub fn folding_ranges(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
) -> Vec<FoldingRange> {
    if source.is_empty() {
        return Vec::new();
    }

    let analysis = crate::standalone_analysis::analyse_document(
        source,
        dialect,
        registry,
        LexerConfig::for_profile(Some(dialect)),
    );
    folding_ranges_with_analysis(source, &analysis)
}
