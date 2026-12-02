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

//! `tmsh::builtin_tabc` command.
use tcl_dialect::model::SpecSurface;
use tcl_dialect::surface;
use tcl_registry::prelude::*;
const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "tmsh::builtin_tabc ?args?",
    ..FormSpec::DEFAULT
}];

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "tmsh::builtin_tabc",
        surface: Some(surface![
            SpecSurface::package("iapps"),
            SpecSurface::package("tmsh")
        ]),
        arity: Arity::at_least(0),
        hover: Some(HoverSnippet::brief(
            "Displays the same tab completion results as a built-in command.",
            &["tmsh::builtin_tabc ?args?"],
            "F5",
        )),
        forms: FORMS,
        ..CommandSpec::DEFAULT
    }
}
