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

//! Tcllib `cmdline` command surface.

mod cmdline_getargv0;
mod cmdline_getfiles;
mod cmdline_getknownopt;
mod cmdline_getknownoptions;
mod cmdline_getopt;
mod cmdline_getoptions;
mod cmdline_typedgetopt;
mod cmdline_typedgetoptions;
mod cmdline_typedusage;
mod cmdline_usage;
mod semantics;

use tcl_registry::model::TcllibModule;
use tcl_registry::{CommandSpec, HookTable, Placement, SpecCell, SpecSource, Surface};

static MODULE: TcllibModule = TcllibModule {
    package: "cmdline",
    trains: &["1.5.3"],
    core_floor: Some("8.5"),
    evidence: "cmdline/pkgIndex.tcl",
};

fn specs() -> Vec<CommandSpec> {
    let mut specs = vec![
        cmdline_getargv0::spec(),
        cmdline_getfiles::spec(),
        cmdline_getknownopt::spec(),
        cmdline_getknownoptions::spec(),
        cmdline_getopt::spec(),
        cmdline_getoptions::spec(),
        cmdline_typedgetopt::spec(),
        cmdline_typedgetoptions::spec(),
        cmdline_typedusage::spec(),
        cmdline_usage::spec(),
    ];

    for spec in &mut specs {
        spec.required_package.get_or_insert(MODULE.package);
        spec.surface
            .get_or_insert_with(|| MODULE.core_floor_surface());
    }
    specs
}

static HOOKS: HookTable = HookTable {
    library: Some(&MODULE),
    ..HookTable::EMPTY
};

/// Tcllib's `cmdline` package.
pub static SURFACE: Surface = Surface {
    id: "tcllib:cmdline",
    label: "cmdline",
    blurb: "The Tcllib cmdline package.",
    source_dir: "rust/tcl-lib-cmdline/src",
    specs: SpecSource::Built(specs),
    placement: Placement::Base,
    views: &[],
    hooks: &HOOKS,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: SpecCell::new(),
};
