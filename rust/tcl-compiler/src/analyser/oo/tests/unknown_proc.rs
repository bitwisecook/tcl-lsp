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

//! The dispatch shape extracted from a user-defined `unknown` procedure.

use super::*;

fn param(name: &str) -> ParamDef {
    ParamDef {
        name: name.to_string(),
        has_default: false,
        default_value: None,
    }
}

#[test]
fn extract_unknown_proc_info_empty_body_marks_empty_stub() {
    let mut a = Analyser::new();
    let info = a.extract_unknown_proc_info("", &[param("cmd"), param("args")]);
    assert!(info.empty_stub);
    assert_eq!(info.dispatch_targets.len(), 0);
}

#[test]
fn extract_unknown_proc_info_whitespace_body_marks_empty_stub() {
    let mut a = Analyser::new();
    let info = a.extract_unknown_proc_info("   \n  \t ", &[param("cmd"), param("args")]);
    assert!(info.empty_stub);
}
