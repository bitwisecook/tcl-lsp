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

use tcl_session::dialects::{
    DialectInputs, closed_file_language_id, detected_dialect, resolve_dialect,
    resolve_source_dialect,
};

#[test]
fn source_resolution_normalises_lone_cr_and_keeps_the_caller_default() {
    let source = "# header\r# tcl-dialect: tcl8.4\rset x 1\r";
    assert_eq!(detected_dialect(source, None), None);
    assert_eq!(resolve_source_dialect(source, None, "tcl9.0"), "tcl8.4");
    assert_eq!(
        resolve_source_dialect("set x 1\n", None, "tcl9.0"),
        "tcl9.0"
    );
}

#[test]
fn editor_choices_and_special_basename_precede_authored_hints() {
    for (override_name, language_id, basename, expected) in [
        (Some("tcl8.5"), "tcl-irule", Some("f5-bigip"), "tcl8.5"),
        (None, "tcl-irule", Some("f5-bigip"), "f5-irules"),
        (None, "tcl-bigip", None, "f5-bigip"),
        (None, "f5-bigip", None, "f5-bigip"),
        (None, "tcl90", Some("f5-bigip"), "f5-bigip"),
        (None, "tcl90", None, "tcl9.0"),
        (None, "tcl", Some("f5-bigip"), "f5-bigip"),
        (None, "tcl", None, "tcl8.4"),
        (None, "plaintext", None, "tcl8.6"),
    ] {
        assert_eq!(
            resolve_dialect(
                DialectInputs {
                    document_override: override_name,
                    editor_language_id: Some(language_id),
                    source: "# header\r# tcl-dialect: tcl8.4\rset x 1\r",
                    filename: Some("file:///project/rule.irule"),
                    session_default: "tcl8.6",
                },
                || basename,
                [],
            ),
            expected,
            "editor ID {language_id}, override {override_name:?}, basename {basename:?}"
        );
    }
}

#[test]
fn a_closed_file_extension_is_a_specific_editor_id() {
    let filename = "file:///project/rule.irule";
    assert_eq!(
        resolve_dialect(
            DialectInputs {
                editor_language_id: Some(closed_file_language_id(filename)),
                source: "# tcl-dialect: tcl8.4\n",
                filename: Some(filename),
                session_default: "tcl8.6",
                ..DialectInputs::default()
            },
            || None,
            [],
        ),
        "f5-irules"
    );
}

#[test]
fn filename_then_deepest_folder_then_session_default() {
    let folders = [
        ("file:///project", "jim"),
        ("file:///project/nested/", "tcl9.0"),
        ("file:///project/nested/", "tcl8.4"),
    ];
    for (filename, expected) in [
        ("file:///project/nested/rule.irule", "f5-irules"),
        ("file:///project/nested/plain.tcl", "tcl9.0"),
        ("file:///project/nested-other/plain.tcl", "jim"),
        ("file:///project-other/plain.tcl", "tcl8.6"),
    ] {
        assert_eq!(
            resolve_dialect(
                DialectInputs {
                    source: "set x 1\n",
                    filename: Some(filename),
                    session_default: "tcl8.6",
                    ..DialectInputs::default()
                },
                || None,
                folders,
            ),
            expected,
            "{filename}"
        );
    }
}
