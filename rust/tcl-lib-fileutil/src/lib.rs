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

//! Tcllib `fileutil` command surface.

mod fileutil_appendtofile;
mod fileutil_cat;
mod fileutil_filetype;
mod fileutil_find;
mod fileutil_findbypattern;
mod fileutil_foreachline;
mod fileutil_fullnormalize;
mod fileutil_grep;
mod fileutil_insertintofile;
mod fileutil_install;
mod fileutil_jail;
mod fileutil_lexnormalize;
mod fileutil_maketempdir;
mod fileutil_relative;
mod fileutil_relativeurl;
mod fileutil_removefromfile;
mod fileutil_replaceinfile;
mod fileutil_stripn;
mod fileutil_strippwd;
mod fileutil_tempdir;
mod fileutil_tempdirreset;
mod fileutil_tempfile;
mod fileutil_test;
mod fileutil_touch;
mod fileutil_updateinplace;
mod fileutil_writefile;
mod misc_ext;
mod semantics;

use tcl_registry::model::TcllibModule;
use tcl_registry::{CommandSpec, HookTable, Placement, SpecCell, SpecSource, Surface};

static MODULE: TcllibModule = TcllibModule {
    package: "fileutil",
    trains: &["1.16.3"],
    core_floor: Some("8.5"),
    evidence: "fileutil/pkgIndex.tcl",
};

fn specs() -> Vec<CommandSpec> {
    let mut specs = vec![
        fileutil_appendtofile::spec(),
        fileutil_cat::spec(),
        fileutil_filetype::spec(),
        fileutil_find::spec(),
        fileutil_findbypattern::spec(),
        fileutil_foreachline::spec(),
        fileutil_fullnormalize::spec(),
        fileutil_grep::spec(),
        fileutil_insertintofile::spec(),
        fileutil_install::spec(),
        fileutil_jail::spec(),
        fileutil_lexnormalize::spec(),
        fileutil_maketempdir::spec(),
        fileutil_relative::spec(),
        fileutil_relativeurl::spec(),
        fileutil_removefromfile::spec(),
        fileutil_replaceinfile::spec(),
        fileutil_stripn::spec(),
        fileutil_strippwd::spec(),
        fileutil_tempdir::spec(),
        fileutil_tempdirreset::spec(),
        fileutil_tempfile::spec(),
        fileutil_test::spec(),
        fileutil_touch::spec(),
        fileutil_updateinplace::spec(),
        fileutil_writefile::spec(),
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

/// Tcllib's `fileutil` package.
pub static SURFACE: Surface = Surface {
    id: "tcllib:fileutil",
    label: "fileutil",
    blurb: "The Tcllib fileutil package.",
    source_dir: "rust/tcl-lib-fileutil/src",
    specs: SpecSource::Built(specs),
    placement: Placement::Base,
    views: &[],
    hooks: &HOOKS,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: SpecCell::new(),
};
