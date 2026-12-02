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

//! `TclCompileStringReplaceCmd` (C8.6, C9.0 and C9.1).
//!
//! The subject word is always compiled first. Compile-known indices select
//! one of the immediate-range recipes; otherwise `genericReplace` pushes the
//! index words and the replacement (or `""`) for `STR_REPLACE`. Any other
//! word count fails the member compiler.

use crate::native_compilation::NativeCompilerImplementationLookup;

/// The original private `string replace` worker its compiler names.
pub const STRING_REPLACE_IMPLEMENTATION: NativeCompilerImplementationLookup =
    NativeCompilerImplementationLookup {
        ensemble: "::string",
        member: "replace",
        slot: "::tcl::string::replace",
        command: "string",
        prepended: &["replace"],
    };
