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
fn unavailable_member_wire_has_no_clickable_empty_census() {
    for coverage in [
        ReadonlyReferenceCoverage::Partial,
        ReadonlyReferenceCoverage::Unavailable,
    ] {
        let report = OriginalReadonlyReferenceReport {
            locations: Vec::new(),
            coverage,
        };
        let command = report.lens_command(
            &"file:///readonly-empty.tcl".parse().unwrap(),
            Position::new(0, 0),
        );
        assert_eq!(command.title, "References unavailable");
        assert_eq!(command.command, "");
        assert!(command.arguments.is_none());
    }
    for coverage in [
        ReadonlyReferenceCoverage::ExistingInventory,
        ReadonlyReferenceCoverage::CompleteSourceOccurrenceCensus,
    ] {
        let report = OriginalReadonlyReferenceReport {
            locations: Vec::new(),
            coverage,
        };
        let command = report.lens_command(
            &"file:///readonly-empty.tcl".parse().unwrap(),
            Position::new(0, 0),
        );
        assert_eq!(command.title, "0 references");
        assert_eq!(command.command, "tcl-lsp.showReferences");
    }
}
