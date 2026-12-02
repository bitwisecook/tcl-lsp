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

//! Tcllib `dns` command surface.

mod dns_address;
mod dns_cleanup;
mod dns_cname;
mod dns_configure;
mod dns_dump;
mod dns_error;
mod dns_errorcode;
mod dns_name;
mod dns_reset;
mod dns_resolve;
mod dns_result;
mod dns_status;
mod dns_wait;
mod misc_ext;

use tcl_registry::model::TcllibModule;
use tcl_registry::{CommandSpec, HookTable, Placement, SpecCell, SpecSource, Surface};

static MODULE: TcllibModule = TcllibModule {
    package: "dns",
    trains: &["1.6.1"],
    core_floor: Some("8.5"),
    evidence: "dns/pkgIndex.tcl",
};

fn specs() -> Vec<CommandSpec> {
    let mut specs = vec![
        dns_address::spec(),
        dns_cleanup::spec(),
        dns_cname::spec(),
        dns_configure::spec(),
        dns_dump::spec(),
        dns_error::spec(),
        dns_errorcode::spec(),
        dns_name::spec(),
        dns_reset::spec(),
        dns_resolve::spec(),
        dns_result::spec(),
        dns_status::spec(),
        dns_wait::spec(),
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

/// Tcllib's `dns` package.
pub static SURFACE: Surface = Surface {
    id: "tcllib:dns",
    label: "dns",
    blurb: "The Tcllib dns package.",
    source_dir: "rust/tcl-lib-dns/src",
    specs: SpecSource::Built(specs),
    placement: Placement::Base,
    views: &[],
    hooks: &HOOKS,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: SpecCell::new(),
};
