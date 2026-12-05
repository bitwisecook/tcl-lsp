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
fn decode_of_a_large_buffer_stays_linear_and_reports_once() {
    // A megabyte of valid UTF-8 with one bad byte at the very end: the scan
    // must find it, and must not degrade into per-byte re-validation.
    let mut bytes = "puts hello\n".repeat(90_000).into_bytes();
    let offset = bytes.len();
    bytes.push(0xFF);
    let (_, report) = decode_source(&bytes);
    assert_eq!(report.error_count, 1);
    assert_eq!(report.first_error.map(|e| e.byte_offset), Some(offset));
}

/// #2129: a declared script encoding decodes the bytes as the target's
/// script reader does. The UTF-8 bytes of `É` are two characters to
/// tclsh 8.6.18 run under `LC_ALL=C` (`encoding system` iso8859-1) and one
/// under UTF-8; the report says which encoding produced the text.
#[test]
fn a_declared_script_encoding_decodes_as_the_target_reads() {
    use tcl_cmd_core::encoding::ScriptEncoding;
    let bytes = b"set s \"\xC3\x89\"\n";
    let (auto, auto_report) = decode_source_as(bytes, ScriptEncoding::Auto);
    assert_eq!(auto, "set s \"\u{c9}\"\n");
    assert_eq!(auto_report.encoding, ScriptEncoding::Auto);
    assert!(auto_report.is_faithful());

    let latin1 = ScriptEncoding::parse("iso8859-1").expect("a script encoding");
    let (text, report) = decode_source_as(bytes, latin1);
    assert_eq!(text, "set s \"\u{c3}\u{89}\"\n");
    assert_eq!(report.encoding, latin1);
    assert!(report.is_faithful());

    let utf8 = ScriptEncoding::parse("utf-8").expect("a script encoding");
    let (text, report) = decode_source_as(bytes, utf8);
    assert_eq!(text, auto);
    assert_eq!(report.encoding, utf8);

    let (_, report) = decode_source_as(b"\xFF\xFEs\0e\0t\0", latin1);
    assert!(
        report.requires_abstention(),
        "a UTF-16 BOM is not script text"
    );
}
