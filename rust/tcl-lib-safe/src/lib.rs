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

mod reference_safe_helpers;

#[path = "safe__interpaddtoaccesspath.rs"]
mod safe_interpaddtoaccesspath;
#[path = "safe__interpconfigure.rs"]
mod safe_interpconfigure;
#[path = "safe__interpcreate.rs"]
mod safe_interpcreate;
#[path = "safe__interpdelete.rs"]
mod safe_interpdelete;
#[path = "safe__interpfindinaccesspath.rs"]
mod safe_interpfindinaccesspath;
#[path = "safe__interpinit.rs"]
mod safe_interpinit;
#[path = "safe__setlogcmd.rs"]
mod safe_setlogcmd;
#[path = "safe__setsyncmode.rs"]
mod safe_setsyncmode;

use tcl_registry::spec::CommandSpec;

/// Return the command specifications for this surface.
#[must_use]
pub fn command_specs() -> Vec<CommandSpec> {
    let mut specs = reference_safe_helpers::specs();
    specs.push(safe_interpaddtoaccesspath::spec());
    specs.push(safe_interpconfigure::spec());
    specs.push(safe_interpcreate::spec());
    specs.push(safe_interpdelete::spec());
    specs.push(safe_interpfindinaccesspath::spec());
    specs.push(safe_interpinit::spec());
    specs.push(safe_setlogcmd::spec());
    specs.push(safe_setsyncmode::spec());
    specs
}

/// The bundled library surface.
pub static SURFACE: tcl_registry::Surface = tcl_registry::Surface {
    id: "safe",
    label: "Tcl safe",
    blurb: "Commands shipped with Tcl.",
    source_dir: "rust/tcl-lib-safe/src",
    specs: tcl_registry::SpecSource::Built(command_specs),
    placement: tcl_registry::Placement::Base,
    views: &[],
    hooks: &tcl_registry::HookTable::EMPTY,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: tcl_registry::SpecCell::new(),
};
