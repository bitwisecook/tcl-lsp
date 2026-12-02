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

//! `TclCompileStringInsertCmd` (C9.0 and C9.1).
//!
//! A compile-known index selects a prepend, an append or a splice of the
//! string and the insertion. A dynamic index, or any word count but three
//! operands, fails the member compiler.

use crate::native_compilation::NativeCompilerImplementationLookup;

/// The original private `string insert` worker its compiler names.
pub const STRING_INSERT_IMPLEMENTATION: NativeCompilerImplementationLookup =
    NativeCompilerImplementationLookup {
        ensemble: "::string",
        member: "insert",
        slot: "::tcl::string::insert",
        command: "string",
        prepended: &["insert"],
    };
