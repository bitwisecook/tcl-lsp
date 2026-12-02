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

use tcl_registry::{CommandRegistry, InvocationWords};

#[test]
fn variable_write_projection_roots_registry_global_option_targets() {
    crate::install_surfaces();
    let reg = tcl_registry::model::semantic::SemanticContext::for_environment("tk").commands();
    let arguments = [
        tcl_registry::InvocationWord::Literal(".e"),
        tcl_registry::InvocationWord::Literal("-textvariable"),
        tcl_registry::InvocationWord::Literal("value"),
    ];
    let projection = reg.variable_write_projection(InvocationWords::structured(
        tcl_registry::InvocationWord::Literal("entry"),
        &arguments,
    ));

    assert_eq!(projection.literal_names, ["::value"]);
    assert!(!projection.opaque_variable_frame);
    assert!(
        CommandRegistry::build_default()
            .variable_write_projection(InvocationWords::structured(
                tcl_registry::InvocationWord::Literal("entry"),
                &arguments,
            ))
            .literal_names
            .is_empty(),
        "an unprovided catalogue widget cannot establish its option targets"
    );
}
