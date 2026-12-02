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

//! C8.6 to C9.1's `TclCompileStringIsCmd` over a compile-known class.
//!
//! The subject is compiled once, followed by the class branch's test. A
//! dynamic class, `-failindex` and other options stay unknown here.

use crate::native_compilation::NativeCompilerImplementationLookup;

/// The real C8.5+ private worker; its compiler hook arrives in C8.6.
pub const STRING_IS_IMPLEMENTATION: NativeCompilerImplementationLookup =
    NativeCompilerImplementationLookup {
        ensemble: "::string",
        member: "is",
        slot: "::tcl::string::is",
        command: "string",
        prepended: &["is"],
    };
