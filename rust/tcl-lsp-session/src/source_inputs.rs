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

//! Mutations and retained class information for tracked source inputs.

use std::sync::Arc;

use salsa::Setter as _;
use tcl_lsp_db::{SourceFile, TclDatabase};
use tcl_model::class_factories::ClassFactoryIndex;

/// Store the current analysis bytes and path in an existing or new input.
///
/// Retired inputs can be reused across delete and recreate cycles. A newly
/// admitted file can start with the published class factories so its first
/// analysis and workspace index see the same project evidence as its peers.
#[must_use]
pub fn replace_source_input(
    db: &mut TclDatabase,
    previous: Option<SourceFile>,
    text: &str,
    dialect: &str,
    analyser_path: Option<&str>,
    factory_seed: Option<&Arc<ClassFactoryIndex>>,
) -> SourceFile {
    let text = tcl_lexer::normalise_lone_cr(text).into_owned();
    let path = analyser_path.map(str::to_owned);
    let file = if let Some(file) = previous {
        file.set_path(db).to(path);
        file.set_text(db).to(text);
        file.set_dialect(db).to(dialect.to_owned());
        file
    } else {
        SourceFile::new(db, text, dialect.to_owned(), path)
    };
    if let Some(seed) = factory_seed {
        file.set_workspace_class_factories(db)
            .to(Some(Arc::clone(seed)));
    }
    file
}

/// Release the payload of a source that is no longer a project member.
pub fn clear_retired_source(db: &mut TclDatabase, file: SourceFile) {
    file.set_text(db).to(String::new());
    file.set_external_call_sites(db).to(None);
}

/// Find the broadest factory index currently published in the project.
///
/// During propagation, different members can still carry different
/// generations. The broadest index seeds incoming sources until convergence.
#[must_use]
pub fn published_class_factories(
    db: &TclDatabase,
    files: impl Iterator<Item = SourceFile>,
) -> Option<Arc<ClassFactoryIndex>> {
    files
        .filter_map(|file| file.workspace_class_factories(db).clone())
        .max_by_key(|index| index.len())
}

/// Check whether a captured provider still has its tracked text and dialect.
#[must_use]
pub fn matches_source_input(db: &TclDatabase, file: SourceFile, text: &str, dialect: &str) -> bool {
    file.text(db).as_str() == text && file.dialect(db) == dialect
}
