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

//! Tcllib `report` command surface.

mod report_defstyle;
mod report_report;
mod report_rmstyle;
mod report_stylearguments;
mod report_stylebody;
mod report_styles;

use tcl_registry::model::TcllibModule;
use tcl_registry::{CommandSpec, HookTable, Placement, SpecCell, SpecSource, Surface};

static MODULE: TcllibModule = TcllibModule {
    package: "report",
    trains: &["0.5"],
    core_floor: Some("8.5"),
    evidence: "report/pkgIndex.tcl",
};

fn specs() -> Vec<CommandSpec> {
    let mut specs = vec![
        report_defstyle::spec(),
        report_report::spec(),
        report_rmstyle::spec(),
        report_stylearguments::spec(),
        report_stylebody::spec(),
        report_styles::spec(),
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

/// Tcllib's `report` package.
pub static SURFACE: Surface = Surface {
    id: "tcllib:report",
    label: "report",
    blurb: "The Tcllib report package.",
    source_dir: "rust/tcl-lib-report/src",
    specs: SpecSource::Built(specs),
    placement: Placement::Base,
    views: &[],
    hooks: &HOOKS,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: SpecCell::new(),
};
