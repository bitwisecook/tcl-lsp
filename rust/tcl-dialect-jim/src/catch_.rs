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

//! Jim catch command.

use tcl_dialect::model::{Family, SpecSurface};
use tcl_dialect::surface;
use tcl_registry::prelude::*;

fn jim_roles(arguments: &[&str]) -> Vec<(u8, ArgRole)> {
    let dialect = tcl_native_model::InvocationDialect::of_point(
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
    );
    let tcl_registry::catch_invocation::CatchInvocationSelection::Valid(selected) =
        tcl_registry::catch_invocation::select_catch_invocation(
            tcl_registry::InvocationArguments::literals(arguments),
            dialect,
        )
    else {
        return Vec::new();
    };
    let mut roles = Vec::new();
    if let Ok(index) = u8::try_from(selected.script_at) {
        roles.push((index, ArgRole::Body));
    }
    for index in [selected.result_var_at, selected.options_var_at]
        .into_iter()
        .flatten()
    {
        if let Ok(index) = u8::try_from(index) {
            roles.push((index, ArgRole::VarWrite));
        }
    }
    roles
}

/// Jim's one form; the C Tcl forms belong to releases this row never reaches.
const JIM_FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "catch ?-?no?code ...? ?--? script ?resultVarName? ?optionsVarName?",
    surface: Some(surface![SpecSurface::core_in(
        Family::Jim,
        &[("0.84", None)]
    )]),
    ..FormSpec::DEFAULT
}];

/// Jim's completion-switch grammar and positional capture variables.
pub fn jim_spec() -> CommandSpec {
    CommandSpec {
        surface: Some(surface![SpecSurface::core_in(
            Family::Jim,
            &[("0.84", None)]
        )]),
        forms: JIM_FORMS,
        arity: Arity::at_least(1),
        arg_roles: &[],
        arg_role_resolver: Some(jim_roles),
        arg_role_resolver_roles: &[ArgRole::Body, ArgRole::VarWrite],
        inline_codegen_hook: None,
        ..tcl_dialect_tcl::jim_base::catch()
    }
}
