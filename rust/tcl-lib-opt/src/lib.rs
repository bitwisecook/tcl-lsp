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

//! Tcl bundled library command specifications.

#[path = "tcl__optkeydelete.rs"]
mod tcl_optkeydelete;
#[path = "tcl__optkeyerror.rs"]
mod tcl_optkeyerror;
#[path = "tcl__optkeyparse.rs"]
mod tcl_optkeyparse;
#[path = "tcl__optkeyregister.rs"]
mod tcl_optkeyregister;
#[path = "tcl__optparse.rs"]
mod tcl_optparse;
#[path = "tcl__optproc.rs"]
mod tcl_optproc;
#[path = "tcl__optprocarggiven.rs"]
mod tcl_optprocarggiven;

use tcl_registry::spec::CommandSpec;

/// Return the command specifications for this surface.
#[must_use]
pub fn command_specs() -> Vec<CommandSpec> {
    vec![
        tcl_optkeydelete::spec(),
        tcl_optkeyparse::spec(),
        tcl_optprocarggiven::spec(),
        tcl_optkeyerror::spec(),
        tcl_optparse::spec(),
        tcl_optproc::spec(),
        tcl_optkeyregister::spec(),
    ]
}

/// The bundled library surface.
pub static SURFACE: tcl_registry::Surface = tcl_registry::Surface {
    id: "opt",
    label: "Tcl opt",
    blurb: "Commands shipped with Tcl.",
    source_dir: "rust/tcl-lib-opt/src",
    specs: tcl_registry::SpecSource::Built(command_specs),
    placement: tcl_registry::Placement::Base,
    views: &[],
    hooks: &tcl_registry::HookTable::EMPTY,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: tcl_registry::SpecCell::new(),
};
