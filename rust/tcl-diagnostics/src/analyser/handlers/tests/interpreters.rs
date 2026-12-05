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

//! `interp create` and the isolation of scripts evaluated in a child interpreter.

use super::*;

#[test]
fn interp_create_value_words_unchanged_for_bare_and_flagged_forms_issue_1025() {
    // TN — the shapes that already worked must be byte-for-byte
    // unchanged by the switch to list parsing.
    assert_eq!(
        elements("[interp create -safe -- name]"),
        Some(vec![
            "interp".into(),
            "create".into(),
            "-safe".into(),
            "--".into(),
            "name".into()
        ])
    );
    assert_eq!(
        elements("[interp create]"),
        Some(vec!["interp".into(), "create".into()])
    );
    // Only one whole bracketed substitution is a call.
    assert_eq!(elements("interp create child"), None);
}
