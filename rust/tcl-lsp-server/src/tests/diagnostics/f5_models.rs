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

//! BIG-IP configuration and iApp APL reports.

use super::*;

/// `is_apl_source` matches by APL language id or `*.apl` / `presentation`
/// basename.
#[test]
fn is_apl_source_detects_apl_documents() {
    let apl_ext = Uri::from_str("file:///app/iapp/foo.apl").unwrap();
    let presentation = Uri::from_str("file:///app/iapp/presentation").unwrap();
    let plain = Uri::from_str("file:///app/util.tcl").unwrap();
    assert!(is_apl_source(&apl_ext, "tcl"));
    assert!(is_apl_source(&presentation, "tcl"));
    // An explicit APL language id wins regardless of basename.
    assert!(is_apl_source(&plain, "tcl-apl"));
    // A plain Tcl document is not an APL source.
    assert!(!is_apl_source(&plain, "tcl"));
}
