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

//! W124 malformed IP literals and W233 division by zero.

#[test]
fn ipv6_candidate_scanner_extracts_runs() {
    let c = super::super::super::find_ipv6_candidates("addr fe80::1 end");
    assert_eq!(c, vec!["fe80::1"]);
    // A bare hextet pair (only one colon → <2 groups) is not a
    // candidate; a full address is.
    assert_eq!(
        super::super::super::find_ipv6_candidates("ab:cd"),
        [] as [&str; 0]
    );
    assert_eq!(
        super::super::super::find_ipv6_candidates("2001:db8::8a2e:370:7334"),
        vec!["2001:db8::8a2e:370:7334"]
    );
}
