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

//! `TclCompileStringMapCmd` (C8.6, C9.0 and C9.1).
//!
//! A compile-known two-element map emits its key and replacement literals,
//! the subject word and `STR_MAP`; an empty key pushes only the subject. A
//! dynamic, malformed or other-length map selects `TclCompileBasic2ArgCmd`.
//! Any other word count fails the member compiler: the public ensemble then
//! invokes the implementation through `INVOKE_REPLACE`, while a direct call
//! of the private worker compiles as an ordinary invocation.

use crate::native_compilation::NativeCompilerImplementationLookup;

/// The original private `string map` worker its compiler names.
pub const STRING_MAP_IMPLEMENTATION: NativeCompilerImplementationLookup =
    NativeCompilerImplementationLookup {
        ensemble: "::string",
        member: "map",
        slot: "::tcl::string::map",
        command: "string",
        prepended: &["map"],
    };
