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

use super::imm_index;
use tcl_bytecode::INDEX_END;

#[test]
fn imm_index_decodes_literal_and_end_relative() {
    // A plain non-negative immediate is the literal index.
    assert_eq!(imm_index(3, 10), 3);
    assert_eq!(imm_index(0, 10), 0);
    // `INDEX_END` is `end`; `INDEX_END - k` is `end-k`.
    assert_eq!(imm_index(INDEX_END, 10), 9);
    assert_eq!(imm_index(INDEX_END - 1, 10), 8);
    // `end` of an empty list is -1 (one before the first slot).
    assert_eq!(imm_index(INDEX_END, 0), -1);
}
