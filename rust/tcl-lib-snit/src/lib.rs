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

//! Tcllib `snit` command surface.

mod grammar;
mod snit_compile;
mod snit_macro;
mod snit_method;
mod snit_type;
mod snit_typemethod;
mod snit_widget;
mod snit_widgetadaptor;

use tcl_registry::model::TcllibModule;
use tcl_registry::{CommandSpec, HookTable, Placement, SpecCell, SpecSource, Surface};

static MODULE: TcllibModule = TcllibModule {
    // Two trains, and the 2.x one is itself guarded: the index offers
    // snit 2.3.4 only when the core satisfies `8.5 9`, while 1.4.3 is
    // offered unconditionally.
    package: "snit",
    trains: &["2.3.4", "1.4.3"],
    core_floor: Some("8.5"),
    evidence: "snit/pkgIndex.tcl",
};

fn specs() -> Vec<CommandSpec> {
    let mut specs = vec![
        snit_compile::spec(),
        snit_macro::spec(),
        snit_method::spec(),
        snit_type::spec(),
        snit_typemethod::spec(),
        snit_widget::spec(),
        snit_widgetadaptor::spec(),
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
    definition_body: &[
        ("snit", &grammar::SNIT_GRAMMAR),
        ("snit-widget", &grammar::SNIT_WIDGET_GRAMMAR),
    ],
    ..HookTable::EMPTY
};

/// Tcllib's `snit` package.
pub static SURFACE: Surface = Surface {
    id: "tcllib:snit",
    label: "snit",
    blurb: "The Tcllib snit package.",
    source_dir: "rust/tcl-lib-snit/src",
    specs: SpecSource::Built(specs),
    placement: Placement::Base,
    views: &[],
    hooks: &HOOKS,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: SpecCell::new(),
};
