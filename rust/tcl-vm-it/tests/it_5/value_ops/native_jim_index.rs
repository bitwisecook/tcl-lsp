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

//! Jim index, string replacement and C string-cache controls moved from
//! `tcl-vm`'s `value_ops::native_jim_index`.

mod c84_integer_result_tests;
mod direct_binary_native_rows634a;
mod indexed_binary_native_projections633;
mod original_index_range_native_rows635;
mod parsed_empty_duplicate_control;
mod replacement_native_rows629;
mod tests;
