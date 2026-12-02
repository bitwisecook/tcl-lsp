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

//! Tcllib `ip` command surface.

mod ip_collapse;
mod ip_contract;
mod ip_equal;
mod ip_is;
mod ip_mask;
mod ip_normalize;
mod ip_prefix;
mod ip_subtract;
mod ip_type;
mod ip_version;
mod misc_ext;

use tcl_registry::model::TcllibModule;
use tcl_registry::{CommandSpec, HookTable, Placement, SpecCell, SpecSource, Surface};

static MODULE: TcllibModule = TcllibModule {
    package: "ip",
    trains: &["1.5.1"],
    core_floor: Some("8.5"),
    evidence: "dns/pkgIndex.tcl",
};

fn specs() -> Vec<CommandSpec> {
    let mut specs = vec![
        ip_collapse::spec(),
        ip_contract::spec(),
        ip_equal::spec(),
        ip_is::spec(),
        ip_mask::spec(),
        ip_normalize::spec(),
        ip_prefix::spec(),
        ip_subtract::spec(),
        ip_type::spec(),
        ip_version::spec(),
    ];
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

/// Tcllib's `ip` package.
pub static SURFACE: Surface = Surface {
    id: "tcllib:ip",
    label: "ip",
    blurb: "The Tcllib ip package.",
    source_dir: "rust/tcl-lib-ip/src",
    specs: SpecSource::Built(specs),
    placement: Placement::Base,
    views: &[],
    hooks: &HOOKS,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: SpecCell::new(),
};
