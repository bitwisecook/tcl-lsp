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

//! The Tcllib Tool class definer.

use crate::commands::tcl::{dialect_definition_script_timing, oo_definer_arg_roles};
use crate::prelude::*;

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "tool::define",
        traits: Traits::NOT_PROC_FACTORY
            | Traits::INSTALLS_NAMED_DEFINITION
            | Traits::NEVER_INLINE_BODY,
        arity: Arity::at_least(1),
        arg_roles: &[(0, ArgRole::Name)],
        arg_role_resolver: Some(oo_definer_arg_roles),
        arg_role_resolver_roles: &[ArgRole::CommandName, ArgRole::Body],
        body_kind: BodyKind::Structural,
        script_timing_resolver: Some(dialect_definition_script_timing),
        hover: Some(HoverSnippet::brief(
            "Create a Tool class or extend an existing class.",
            &[
                "tool::define class ?definitionScript?",
                "tool::define class member arg ?arg ...?",
            ],
            "Tcllib tool package",
        )),
        tcllib_package: Some("tool"),
        required_package: Some("tool"),
        definition_body: Some(&crate::definer::TOOL_GRAMMAR),
        analyser_hook: Some(crate::hooks::AnalyserHookId::OoDefine),
        defines_command_at: Some(0),
        ..CommandSpec::DEFAULT
    }
}
