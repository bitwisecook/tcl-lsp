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

use tcl_registry::prelude::*;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "math::constants::constants",
            traits: Traits::empty(),
            arity: Arity::any(),
            hover: Some(HoverSnippet::brief(
                "Import named mathematical constants (pi, e, …) into the caller.",
                &["math::constants::constants ?name ...?"],
                "tcllib math::constants package",
            )),
            tcllib_package: Some("math::constants"),
            required_package: Some("math::constants"),
            ..CommandSpec::DEFAULT
        },
        CommandSpec {
            name: "math::constants::print-constants",
            traits: Traits::empty(),
            arity: Arity::any(),
            hover: Some(HoverSnippet::brief(
                "Print the named mathematical constants and their values.",
                &["math::constants::print-constants ?name ...?"],
                "tcllib math::constants package",
            )),
            tcllib_package: Some("math::constants"),
            required_package: Some("math::constants"),
            ..CommandSpec::DEFAULT
        },
    ]
}
