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

//! Tcllib `yaml` command surface.

mod yaml_dict2yaml;
mod yaml_huddle2yaml;
mod yaml_list2yaml;
mod yaml_setoptions;
mod yaml_yaml2dict;
mod yaml_yaml2huddle;

use tcl_registry::model::TcllibModule;
use tcl_registry::{CommandSpec, HookTable, Placement, SpecCell, SpecSource, Surface};

static MODULE: TcllibModule = TcllibModule {
    package: "yaml",
    trains: &["0.4.2"],
    core_floor: Some("8.5"),
    evidence: "yaml/pkgIndex.tcl",
};

fn specs() -> Vec<CommandSpec> {
    let mut specs = vec![
        yaml_dict2yaml::spec(),
        yaml_huddle2yaml::spec(),
        yaml_list2yaml::spec(),
        yaml_setoptions::spec(),
        yaml_yaml2dict::spec(),
        yaml_yaml2huddle::spec(),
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

/// Tcllib's `yaml` package.
pub static SURFACE: Surface = Surface {
    id: "tcllib:yaml",
    label: "yaml",
    blurb: "The Tcllib yaml package.",
    source_dir: "rust/tcl-lib-yaml/src",
    specs: SpecSource::Built(specs),
    placement: Placement::Base,
    views: &[],
    hooks: &HOOKS,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: SpecCell::new(),
};
