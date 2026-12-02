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

use super::{
    NativeClockReading as Reading, NativeCompilationWordShape as Shape, clock_reading_value,
};
use tcl_dialect::TclVersion;

#[test]
fn clock_reading_selects_only_proven_forms_in_tcl_8_6_to_9_1() {
    for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        for (reading, selector) in [
            (Reading::Clicks, 0),
            (Reading::Microseconds, 1),
            (Reading::Milliseconds, 2),
            (Reading::Seconds, 3),
        ] {
            assert_eq!(
                clock_reading_value(reading, None, &[], version),
                Some(selector)
            );
            assert_eq!(
                clock_reading_value(reading, None, &[], TclVersion::V8_5),
                None
            );
        }
        for (word, selector) in [
            (b"-mic".as_slice(), 1),
            (b"-mil".as_slice(), 2),
            (b"-microseconds".as_slice(), 1),
        ] {
            assert_eq!(
                clock_reading_value(Reading::Clicks, Some(word), &[Shape::Literal], version),
                Some(selector)
            );
        }
        // tclsh 9.1.0 compiles `clock clicks -mi` to `clockRead micros`.
        assert_eq!(
            clock_reading_value(Reading::Clicks, Some(b"-mi"), &[Shape::Literal], version),
            (version == TclVersion::V9_1).then_some(1)
        );
        for (word, shape) in [
            (b"-m".as_slice(), Shape::Literal),
            (b"-mic".as_slice(), Shape::BackslashLiteral),
            (b"-other".as_slice(), Shape::Literal),
        ] {
            assert_eq!(
                clock_reading_value(Reading::Clicks, Some(word), &[shape], version),
                None
            );
        }
    }
}
