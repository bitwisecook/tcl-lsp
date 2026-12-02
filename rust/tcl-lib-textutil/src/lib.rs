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

//! Tcllib `textutil` command surface.

mod misc_ext;
mod textutil_adjust;
mod textutil_blank;
mod textutil_cap;
mod textutil_capeachword;
mod textutil_chop;
mod textutil_indent;
mod textutil_longestcommonprefix;
mod textutil_longestcommonprefixlist;
mod textutil_splitn;
mod textutil_splitx;
mod textutil_strrepeat;
mod textutil_tabify;
mod textutil_tabify2;
mod textutil_tail;
mod textutil_trim;
mod textutil_trimemptyheading;
mod textutil_trimleft;
mod textutil_trimprefix;
mod textutil_trimright;
mod textutil_uncap;
mod textutil_undent;
mod textutil_untabify;
mod textutil_untabify2;

use tcl_registry::model::TcllibModule;
use tcl_registry::{CommandSpec, HookTable, Placement, SpecCell, SpecSource, Surface};

static MODULE: TcllibModule = TcllibModule {
    package: "textutil",
    trains: &["0.10"],
    core_floor: Some("8.5"),
    evidence: "textutil/pkgIndex.tcl",
};

fn specs() -> Vec<CommandSpec> {
    let mut specs = vec![
        textutil_adjust::spec(),
        textutil_blank::spec(),
        textutil_cap::spec(),
        textutil_capeachword::spec(),
        textutil_chop::spec(),
        textutil_indent::spec(),
        textutil_longestcommonprefix::spec(),
        textutil_longestcommonprefixlist::spec(),
        textutil_splitn::spec(),
        textutil_splitx::spec(),
        textutil_strrepeat::spec(),
        textutil_tabify::spec(),
        textutil_tabify2::spec(),
        textutil_tail::spec(),
        textutil_trim::spec(),
        textutil_trimemptyheading::spec(),
        textutil_trimleft::spec(),
        textutil_trimprefix::spec(),
        textutil_trimright::spec(),
        textutil_uncap::spec(),
        textutil_undent::spec(),
        textutil_untabify::spec(),
        textutil_untabify2::spec(),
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

/// Tcllib's `textutil` package.
pub static SURFACE: Surface = Surface {
    id: "tcllib:textutil",
    label: "textutil",
    blurb: "The Tcllib textutil package.",
    source_dir: "rust/tcl-lib-textutil/src",
    specs: SpecSource::Built(specs),
    placement: Placement::Base,
    views: &[],
    hooks: &HOOKS,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: SpecCell::new(),
};
