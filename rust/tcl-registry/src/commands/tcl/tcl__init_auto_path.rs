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
//! `tcl::InitAutoPath` — set `auto_path` at start-up (Tcl 9.1).
//!
//! `generic/tclInterp.c` (9.1.0, `InitAutoPathObjCmd`) registers it in every
//! interpreter, and 9.1's `init.tcl` calls it where 9.0's works the path out
//! in script. It has no manual page. A safe interpreter has it too, visible:
//! there it only sets a missing `auto_path` to the empty string.

use crate::prelude::*;
use tcl_dialect::model::SpecSurface;

const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "tcl::InitAutoPath",
    ..FormSpec::DEFAULT
}];

/// Command spec for `tcl::InitAutoPath`.
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "tcl::InitAutoPath",
        runtime_backing: RuntimeBacking::shipped("tcl::InitAutoPath"),
        surface: Some(SpecSurface::TCL91),
        arity: Arity::exact(0),
        return_type: Some(TclType::List),
        forms: FORMS,
        hover: Some(HoverSnippet {
            summary: "Set auto_path for this interpreter (Tcl 9.1.0).",
            synopsis: &["tcl::InitAutoPath"],
            snippet: "Undocumented: Tcl 9.1's init.tcl calls it at start-up. It takes auto_path, or the directories in env(TCLLIBPATH) where auto_path is unset, and appends those of tcl_library, its parent directory, the lib directory beside the executable's own and the directories in tcl_pkgPath that are not there yet. In a safe interpreter it only sets a missing auto_path to the empty string.",
            source: "Tcl ::tcl::InitAutoPath (undocumented; generic/tclInterp.c)",
            examples: "tcl::InitAutoPath",
            return_value: "The new auto_path, or an empty string in a safe interpreter.",
        }),
        ..CommandSpec::DEFAULT
    }
}
