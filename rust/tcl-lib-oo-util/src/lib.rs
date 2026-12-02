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

//! Tcllib's `oo::util` method helpers for Tcl 8.6 and 8.7.

mod oo_callback;
mod oo_classvariable;
mod oo_link;

use tcl_registry::model::TcllibModule;
use tcl_registry::{CommandSpec, HookTable, Placement, SpecCell, SpecSource, Surface, Traits};

static MODULE: TcllibModule = TcllibModule {
    // The `ooutil` **directory** provides the `oo::util` package —
    // one of the two identity mismatches this table exists to record.
    // Its three commands (`link`, `mymethod`, `classvariable`) are
    package: "oo::util",
    trains: &["1.2.3"],
    core_floor: Some("8.5"),
    evidence: "ooutil/pkgIndex.tcl",
};

fn specs() -> Vec<CommandSpec> {
    let bare = [
        (
            "oo::Helpers::mymethod",
            oo_callback::mymethod_spec_ooutil_86(),
        ),
        (
            "oo::Helpers::classvariable",
            oo_classvariable::spec_ooutil_86(),
        ),
        ("oo::Helpers::link", oo_link::spec_ooutil_86()),
    ];
    let mut specs = Vec::with_capacity(2 * bare.len());
    for (qualified, spec) in bare {
        let mut traits = spec.traits;
        traits.remove(
            Traits::TCLOO_METHOD_CONTEXT
                | Traits::TCLOO_REQUIRES_METHOD_FRAME
                | Traits::TCLOO_BINDS_METHOD_ALIAS,
        );
        specs.push(CommandSpec {
            name: qualified,
            traits,
            implementation_namespace: Some("::oo::Helpers"),
            ..spec.clone()
        });
        specs.push(spec);
    }
    specs
}

static HOOKS: HookTable = HookTable {
    library: Some(&MODULE),
    ..HookTable::EMPTY
};

/// Tcllib's `oo::util` package.
pub static SURFACE: Surface = Surface {
    id: "tcllib:oo::util",
    label: "oo::util",
    blurb: "The Tcllib oo::util package.",
    source_dir: "rust/tcl-lib-oo-util/src",
    specs: SpecSource::Built(specs),
    placement: Placement::Base,
    views: &[],
    hooks: &HOOKS,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: SpecCell::new(),
};
