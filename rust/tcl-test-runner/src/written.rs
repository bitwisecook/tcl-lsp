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

//! Where a file writes its tests.

use std::collections::HashMap;
use std::path::Path;

use tcl_compiler::analyser::Analyser;
use tcl_lexer::LineIndex;
use tcl_registry::DefinedSymbolKind;

/// Where a file writes a test, and what it says of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub line: u32,
    pub description: Option<String>,
}

#[derive(Debug, Default)]
pub struct WrittenTests {
    named: HashMap<String, Written>,
}

impl WrittenTests {
    pub fn read(path: &Path) -> Self {
        std::fs::read(path).map_or_else(
            |_| Self::default(),
            |bytes| Self::of(&String::from_utf8_lossy(&bytes)),
        )
    }

    fn of(source: &str) -> Self {
        let index = LineIndex::new(source);
        let analysis = Analyser::new().analyse(source, tcl_dialect::model::DEFAULT_ENVIRONMENT_ID);
        let mut tests = Self::default();
        for symbol in analysis.all_defined_symbols {
            if symbol.kind == DefinedSymbolKind::Test {
                tests.named.entry(symbol.name).or_insert_with(|| Written {
                    line: index.line_at(symbol.full_span.start()) + 1,
                    description: symbol.detail,
                });
            }
        }
        tests
    }

    pub fn get(&self, name: &str) -> Option<&Written> {
        self.named.get(name)
    }
}
