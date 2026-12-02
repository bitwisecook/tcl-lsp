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

//! Tcllib `csv` command surface.

mod csv_iscomplete;
mod csv_join;
mod csv_joinlist;
mod csv_joinmatrix;
mod csv_read2matrix;
mod csv_read2queue;
mod csv_report;
mod csv_split;
mod csv_split2matrix;
mod csv_split2queue;
mod csv_writematrix;
mod csv_writequeue;

use tcl_registry::model::TcllibModule;
use tcl_registry::{CommandSpec, HookTable, Placement, SpecCell, SpecSource, Surface};

static MODULE: TcllibModule = TcllibModule {
    package: "csv",
    trains: &["0.10"],
    core_floor: Some("8.5"),
    evidence: "csv/pkgIndex.tcl",
};

fn specs() -> Vec<CommandSpec> {
    let mut specs = vec![
        csv_iscomplete::spec(),
        csv_join::spec(),
        csv_joinlist::spec(),
        csv_joinmatrix::spec(),
        csv_read2matrix::spec(),
        csv_read2queue::spec(),
        csv_report::spec(),
        csv_split::spec(),
        csv_split2matrix::spec(),
        csv_split2queue::spec(),
        csv_writematrix::spec(),
        csv_writequeue::spec(),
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

/// Tcllib's `csv` package.
pub static SURFACE: Surface = Surface {
    id: "tcllib:csv",
    label: "csv",
    blurb: "The Tcllib csv package.",
    source_dir: "rust/tcl-lib-csv/src",
    specs: SpecSource::Built(specs),
    placement: Placement::Base,
    views: &[],
    hooks: &HOOKS,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: SpecCell::new(),
};
