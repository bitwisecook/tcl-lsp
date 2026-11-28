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

//! Shared observation helpers for the P02 diagnostics tests: what the public
//! analyser reports for a source, reduced to the spans a test names.

use tcl_core_types::DiagCode;

/// The source text each `code` diagnostic of `source` covers, in report order.
pub(super) fn code_spans<'a>(source: &'a str, dialect: &str, code: DiagCode) -> Vec<&'a str> {
    crate::unit_support::builders::analyse(source, dialect)
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == code)
        .map(|diagnostic| &source[diagnostic.span.as_range()])
        .collect()
}

/// True when the analyser reports `code` anywhere in `source`.
pub(super) fn reports(source: &str, dialect: &str, code: DiagCode) -> bool {
    crate::unit_support::builders::analyse(source, dialect)
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == code)
}
