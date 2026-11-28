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

use super::*;
use tcl_registry::{CommandSpec, Traits};

const SELECTED_DOC: tcl_registry::hover::HoverSnippet =
    tcl_registry::hover::HoverSnippet::brief("selected source provider", &[], "source metadata");
const FOREIGN_DOC: tcl_registry::hover::HoverSnippet = tcl_registry::hover::HoverSnippet::brief(
    "unavailable foreign provider",
    &[],
    "source metadata",
);

fn selected_builtin_filter_registry() -> CommandRegistry {
    let mut registry = CommandRegistry::build_default();
    for (name, selected_traits, foreign_traits, foreign_package) in [
        (
            "catalogue-operator",
            Traits::empty(),
            Traits::OPERATOR_COMMAND,
            None,
        ),
        (
            "catalogue-member",
            Traits::empty(),
            Traits::DEFINITION_BODY_MEMBER_ONLY,
            None,
        ),
        (
            "catalogue-frame",
            Traits::empty(),
            Traits::TCLOO_METHOD_CONTEXT | Traits::TCLOO_REQUIRES_METHOD_FRAME,
            None,
        ),
        (
            "catalogue-package",
            Traits::empty(),
            Traits::empty(),
            Some("Tk"),
        ),
        (
            "catalogue-version",
            Traits::empty(),
            Traits::empty(),
            Some("http"),
        ),
        (
            "catalogue-hidden-member",
            Traits::DEFINITION_BODY_MEMBER_ONLY,
            Traits::empty(),
            None,
        ),
        (
            "catalogue-hidden-frame",
            Traits::TCLOO_METHOD_CONTEXT | Traits::TCLOO_REQUIRES_METHOD_FRAME,
            Traits::empty(),
            None,
        ),
    ] {
        registry.insert(CommandSpec {
            name,
            traits: selected_traits,
            hover: Some(SELECTED_DOC),
            ..CommandSpec::DEFAULT
        });
        registry.insert(CommandSpec {
            name,
            traits: foreign_traits,
            surface: Some(SpecSurface::TCL90),
            required_package: foreign_package,
            lifecycle: tcl_registry::lifecycle::Lifecycle {
                introduced: Some("99.0"),
                ..tcl_registry::lifecycle::Lifecycle::UNSPECIFIED
            },
            hover: Some(FOREIGN_DOC),
            ..CommandSpec::DEFAULT
        });
    }
    registry
}
