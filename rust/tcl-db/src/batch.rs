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

use std::sync::Arc;

use tcl_diagnostics::analyser::{AnalysisResult, NonAsciiMode};

use crate::{AnalyserConfig, SourceFile, TclDatabase, file_analysis};

/// Analyse one in-memory script with its caller's installed `SpecTcl` pack set.
///
/// A standalone script has no workspace evidence or file path. The database
/// is scoped to this call, so no editor state or Salsa type crosses the API.
#[must_use]
pub fn analyse_standalone(source: &str, dialect: &str, spec_pack_key: u64) -> Arc<AnalysisResult> {
    let db = TclDatabase::default();
    let source = SourceFile::new(&db, source.to_owned(), dialect.to_owned(), None);
    let config = AnalyserConfig::new(
        &db,
        Vec::new(),
        NonAsciiMode::default(),
        Vec::new(),
        None,
        None,
        spec_pack_key,
        Vec::new(),
        Vec::new(),
    );
    file_analysis(&db, source, config)
}
