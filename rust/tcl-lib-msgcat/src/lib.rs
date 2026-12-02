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

#[path = "msgcat__mc.rs"]
mod msgcat_mc;
#[path = "msgcat__mcexists.rs"]
mod msgcat_mcexists;
#[path = "msgcat__mcflmset.rs"]
mod msgcat_mcflmset;
#[path = "msgcat__mcflset.rs"]
mod msgcat_mcflset;
#[path = "msgcat__mcforgetpackage.rs"]
mod msgcat_mcforgetpackage;
#[path = "msgcat__mcload.rs"]
mod msgcat_mcload;
#[path = "msgcat__mcloadedlocales.rs"]
mod msgcat_mcloadedlocales;
#[path = "msgcat__mclocale.rs"]
mod msgcat_mclocale;
#[path = "msgcat__mcmax.rs"]
mod msgcat_mcmax;
#[path = "msgcat__mcmset.rs"]
mod msgcat_mcmset;
#[path = "msgcat__mcn.rs"]
mod msgcat_mcn;
#[path = "msgcat__mcpackageconfig.rs"]
mod msgcat_mcpackageconfig;
#[path = "msgcat__mcpackagelocale.rs"]
mod msgcat_mcpackagelocale;
#[path = "msgcat__mcpackagenamespaceget.rs"]
mod msgcat_mcpackagenamespaceget;
#[path = "msgcat__mcpreferences.rs"]
mod msgcat_mcpreferences;
#[path = "msgcat__mcset.rs"]
mod msgcat_mcset;
#[path = "msgcat__mcunknown.rs"]
mod msgcat_mcunknown;
#[path = "msgcat__mcutil.rs"]
mod msgcat_mcutil;

use tcl_registry::spec::CommandSpec;

/// Return the command specifications for this surface.
#[must_use]
pub fn command_specs() -> Vec<CommandSpec> {
    vec![
        msgcat_mc::spec(),
        msgcat_mcexists::spec(),
        msgcat_mcflmset::spec(),
        msgcat_mcflset::spec(),
        msgcat_mcforgetpackage::spec(),
        msgcat_mcload::spec(),
        msgcat_mcloadedlocales::spec(),
        msgcat_mclocale::spec(),
        msgcat_mcmax::spec(),
        msgcat_mcmset::spec(),
        msgcat_mcn::spec(),
        msgcat_mcpackageconfig::spec(),
        msgcat_mcpackagelocale::spec(),
        msgcat_mcpackagenamespaceget::spec(),
        msgcat_mcpreferences::spec(),
        msgcat_mcset::spec(),
        msgcat_mcunknown::spec(),
        msgcat_mcutil::spec(),
    ]
}

/// The bundled library surface.
pub static SURFACE: tcl_registry::Surface = tcl_registry::Surface {
    id: "msgcat",
    label: "Tcl msgcat",
    blurb: "Commands shipped with Tcl.",
    source_dir: "rust/tcl-lib-msgcat/src",
    specs: tcl_registry::SpecSource::Built(command_specs),
    placement: tcl_registry::Placement::Base,
    views: &[],
    hooks: &tcl_registry::HookTable::EMPTY,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: tcl_registry::SpecCell::new(),
};
