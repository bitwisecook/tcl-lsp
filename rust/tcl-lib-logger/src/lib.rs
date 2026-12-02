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

//! Tcllib `logger` command surface.

mod logger_disable;
mod logger_enable;
mod logger_import;
mod logger_init;
mod logger_initnamespace;
mod logger_levels;
mod logger_servicecmd;
mod logger_services;
mod logger_setlevel;
mod logger_walk;

use tcl_registry::model::TcllibModule;
use tcl_registry::{CommandSpec, HookTable, Placement, SpecCell, SpecSource, Surface};

static MODULE: TcllibModule = TcllibModule {
    package: "logger",
    trains: &["0.9.5"],
    core_floor: Some("8.5"),
    evidence: "log/pkgIndex.tcl",
};

fn specs() -> Vec<CommandSpec> {
    let mut specs = vec![
        logger_disable::spec(),
        logger_enable::spec(),
        logger_import::spec(),
        logger_init::spec(),
        logger_initnamespace::spec(),
        logger_levels::spec(),
        logger_servicecmd::spec(),
        logger_services::spec(),
        logger_setlevel::spec(),
        logger_walk::spec(),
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

/// Tcllib's `logger` package.
pub static SURFACE: Surface = Surface {
    id: "tcllib:logger",
    label: "logger",
    blurb: "The Tcllib logger package.",
    source_dir: "rust/tcl-lib-logger/src",
    specs: SpecSource::Built(specs),
    placement: Placement::Base,
    views: &[],
    hooks: &HOOKS,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: SpecCell::new(),
};
