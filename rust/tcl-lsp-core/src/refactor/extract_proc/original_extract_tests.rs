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
fn original_extract_name_search_refuses_unknown_or_fully_occupied_slots() {
    // Implementation contract: naming.refactor.original-extracted-procedure-publication
    // docs/design/analysis/name-resolution-proofs/refactor-original-extracted-procedure-publication.md
    assert!(first_fresh_proc_name(|_| None).is_err());
    assert!(first_fresh_proc_name(|_| Some(true)).is_err());
    assert_eq!(
        first_fresh_proc_name(|name| Some(name != "extracted_proc_3")).unwrap(),
        "extracted_proc_3"
    );
}
