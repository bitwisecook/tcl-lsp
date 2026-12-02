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

//! `destroy` command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
const SIDE_EFFECTS: &[SideEffect] = &[SideEffect {
    target: SideEffectTarget::InterpState,
    writes: true,
    ..SideEffect::DEFAULT
}];

const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "destroy ?window window ...?",
    ..FormSpec::DEFAULT
}];

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "destroy",
        surface: Some(SpecSurface::TK_AND_TCL),
        traits: Traits::FIRE_AND_FORGET_TEARDOWN,
        state_transitions: tcl_registry::knowledge::Knowledge::Partial(
            tcl_registry::state_transition::command_binding::DESTROYS_WINDOWS,
        ),
        teardown_argument_layout: Some(
            tcl_registry::spec::TeardownArgumentLayout::AllEffectivePostHeadArguments,
        ),
        arity: Arity::any(),
        hover: Some(HoverSnippet {
            summary: "Destroy the named windows and all their descendants.",
            synopsis: &["destroy ?window window ...?"],
            snippet: "Destroys the specified windows and all of their descendants. With no windows the command does nothing. If the main window (\".\") is destroyed the entire application is terminated.",
            source: "Tk man page destroy.n",
            examples: "",
            return_value: "",
        }),
        required_package: Some("Tk"),
        warn_missing_import: false,
        forms: FORMS,
        side_effects: tcl_registry::knowledge::Knowledge::declared(SIDE_EFFECTS),
        ..CommandSpec::DEFAULT
    }
}
