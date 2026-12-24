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

use super::*;
#[test]
fn original_scan_field_is_emitted_before_later_grammar_error() {
    // naming.binary.original-object-format-grammar-extent
    // docs/design/analysis/name-resolution-proofs/binary-original-object-format-grammar-extent.md
    let mut assigned = Vec::new();
    let result = scan_values_using(
        b"AB",
        b"a1?",
        &mut |value| {
            assigned.push(value);
            Ok(())
        },
        tcl_dialect::BinaryFormats::default(),
        usize::MAX,
        &mut |_| CmdError::new("bad field specifier \"?\""),
    );
    assert_eq!(assigned, [ScanValue::Bytes(b"A".to_vec())]);
    assert_eq!(
        result.unwrap_err().message_bytes(),
        b"bad field specifier \"?\""
    );
    assert_eq!(
        scan_values(b"AB", b"a1?").unwrap_err().message_bytes(),
        b"bad field specifier \"?\""
    );
}
#[test]
fn original_scan_refused_emission_stops_before_next_field() {
    // naming.binary.original-object-format-grammar-extent
    // docs/design/analysis/name-resolution-proofs/binary-original-object-format-grammar-extent.md
    let mut emissions = 0;
    let mut bad_fields = 0;
    let result = scan_values_using(
        b"AB",
        b"a1?",
        &mut |_| {
            emissions += 1;
            Err("original assignment refusal")
        },
        tcl_dialect::BinaryFormats::default(),
        usize::MAX,
        &mut |_| {
            bad_fields += 1;
            "later grammar refusal"
        },
    );
    assert_eq!(result, Err("original assignment refusal"));
    assert_eq!(emissions, 1);
    assert_eq!(bad_fields, 0);
}
