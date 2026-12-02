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

use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "link ?linkName ...?",
    ..FormSpec::DEFAULT
}];

const HOVER: HoverSnippet = HoverSnippet {
    summary: "expose a method as a bareword command in the object's own namespace",
    synopsis: &["link ?linkName ...?", "link {linkName targetName} ?...?"],
    snippet: "The link command is used within the body of a method, constructor, or destructor to create a command in the object's own private namespace that invokes a method on the current object. Each linkName is either a plain name (aliasing to the method of the same name) or a two-element list {linkName targetName} aliasing linkName to a differently-named method.",
    source: "Tcl man page link.n",
    examples: "",
    return_value: "",
};

/// The Tcllib `ooutil` package's own `::oo::Helpers::link`, the only way

/// to get this spelling under Tcl 8.6/8.7 (core `TclOO` gained it only in

/// 9.0 — see the module doc).

#[must_use]
pub fn spec_ooutil_86() -> CommandSpec {
    CommandSpec {
        name: "link",
        traits: Traits::LANGUAGE_KEYWORD
            .union(Traits::TCLOO_METHOD_CONTEXT)
            .union(Traits::TCLOO_REQUIRES_METHOD_FRAME)
            .union(Traits::TCLOO_BINDS_METHOD_ALIAS),
        surface: Some(SpecSurface::TCL86),
        arity: Arity::any(),
        return_type: Some(TclType::String),
        hover: Some(HOVER),
        forms: FORMS,
        tcllib_package: Some("oo::util"),
        required_package: Some("oo::util"),
        ..CommandSpec::DEFAULT
    }
}
