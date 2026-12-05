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

//! Diagnostics keep the original written source: alias ordinals, selected words, effective roles and fix proposals.

use super::*;

#[test]
fn diagnostic_without_owned_subject_does_not_parse_identity_from_message() {
    let diagnostic = Diagnostic::new(
        DiagCode::W120,
        Span::new(0, 1),
        "requires `package require Tk`",
        Severity::Warning,
    );
    assert!(diagnostic.subject().is_none());
    assert!(diagnostic.required_package_key().is_none());
    assert!(diagnostic.unresolved_command().is_none());
}

#[test]
fn w216_public_value_capture_keeps_whole_provider_rows() {
    // naming.variable.original-w216-literal-replacement-public-values
    // docs/design/analysis/name-resolution-proofs/variable-original-w216-literal-replacement-public-values.md
    // Stored provider observations are checked without rerunning native Tcl
    // or treating their value equality as private identity/editor permission.
    let expected = concat!(
        "dollar 0 1 1 VALUE_dollar\n",
        "quote 0 1 1 VALUE_quote\n",
        "brackets 0 1 1 VALUE_brackets\n",
        "backslash 0 1 1 VALUE_backslash\n",
        "unicode 0 1 1 VALUE_unicode\n",
        "quoted_index 0 1 1 VALUE_quoted_index\n",
        "nested_command 0 1 1 VALUE_nested_command\n",
        "split_root 0 1 1 VALUE_split_root\n",
        "replaced_set CHANGED\n",
    );
    for (provider, stdout, stderr) in [
        (
            "8.4.20",
            include_str!(
                "../../../../../tcl-registry/tests/data/native_w216_literal_replacement_value325/tcl8.4/stdout"
            ),
            include_str!(
                "../../../../../tcl-registry/tests/data/native_w216_literal_replacement_value325/tcl8.4/stderr"
            ),
        ),
        (
            "8.5.19",
            include_str!(
                "../../../../../tcl-registry/tests/data/native_w216_literal_replacement_value325/tcl8.5/stdout"
            ),
            include_str!(
                "../../../../../tcl-registry/tests/data/native_w216_literal_replacement_value325/tcl8.5/stderr"
            ),
        ),
        (
            "8.6.18",
            include_str!(
                "../../../../../tcl-registry/tests/data/native_w216_literal_replacement_value325/tcl8.6/stdout"
            ),
            include_str!(
                "../../../../../tcl-registry/tests/data/native_w216_literal_replacement_value325/tcl8.6/stderr"
            ),
        ),
        (
            "9.0.4",
            include_str!(
                "../../../../../tcl-registry/tests/data/native_w216_literal_replacement_value325/tcl9.0/stdout"
            ),
            include_str!(
                "../../../../../tcl-registry/tests/data/native_w216_literal_replacement_value325/tcl9.0/stderr"
            ),
        ),
        (
            "9.1.0",
            include_str!(
                "../../../../../tcl-registry/tests/data/native_w216_literal_replacement_value325/tcl9.1/stdout"
            ),
            include_str!(
                "../../../../../tcl-registry/tests/data/native_w216_literal_replacement_value325/tcl9.1/stderr"
            ),
        ),
        (
            "jim",
            include_str!(
                "../../../../../tcl-registry/tests/data/native_w216_literal_replacement_value325/jim/stdout"
            ),
            include_str!(
                "../../../../../tcl-registry/tests/data/native_w216_literal_replacement_value325/jim/stderr"
            ),
        ),
    ] {
        assert_eq!(stdout, expected, "{provider}");
        assert!(stderr.is_empty(), "{provider}");
    }
}
