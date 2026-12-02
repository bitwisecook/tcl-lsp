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

//! Tcllib `md5` command surface.

mod md5_md5;
mod misc_ext;

use tcl_registry::model::TcllibModule;
use tcl_registry::{CommandSpec, HookTable, Placement, SpecCell, SpecSource, Surface};

static MODULE: TcllibModule = TcllibModule {
    // Two trains in one index: `md5x.tcl` (2.0.9, the Trf-accelerated
    // rewrite) and `md5.tcl` (1.4.6, the pure-Tcl original).
    package: "md5",
    trains: &["2.0.9", "1.4.6"],
    core_floor: Some("8.5"),
    evidence: "md5/pkgIndex.tcl",
};

fn specs() -> Vec<CommandSpec> {
    let mut specs = vec![md5_md5::spec()];
    specs.extend(misc_ext::specs());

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

/// Tcllib's `md5` package.
pub static SURFACE: Surface = Surface {
    id: "tcllib:md5",
    label: "md5",
    blurb: "The Tcllib md5 package.",
    source_dir: "rust/tcl-lib-md5/src",
    specs: SpecSource::Built(specs),
    placement: Placement::Base,
    views: &[],
    hooks: &HOOKS,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: SpecCell::new(),
};
