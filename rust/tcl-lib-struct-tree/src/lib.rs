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

//! Tcllib `struct::tree` command surface.

mod data_structures;

use tcl_registry::model::TcllibModule;
use tcl_registry::{CommandSpec, HookTable, Placement, SpecCell, SpecSource, Surface};

static MODULE: TcllibModule = TcllibModule {
    // Two trains whose walker APIs are incompatible — 1.x takes
    // `-command` with `%n`/`%a`/`%t` placeholders, 2.x takes
    // `loopvar script` and adds `walkproc`.
    package: "struct::tree",
    trains: &["2.1.3", "1.2.3"],
    core_floor: Some("8.5"),
    evidence: "struct/pkgIndex.tcl",
};

fn specs() -> Vec<CommandSpec> {
    let mut specs = data_structures::specs();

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

/// Tcllib's `struct::tree` package.
pub static SURFACE: Surface = Surface {
    id: "tcllib:struct::tree",
    label: "struct::tree",
    blurb: "The Tcllib struct::tree package.",
    source_dir: "rust/tcl-lib-struct-tree/src",
    specs: SpecSource::Built(specs),
    placement: Placement::Base,
    views: &[],
    hooks: &HOOKS,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: SpecCell::new(),
};
