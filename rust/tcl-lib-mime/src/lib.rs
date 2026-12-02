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

//! Tcllib `mime` command surface.

mod mime_buildmessage;
mod mime_copymessage;
mod mime_field_decode;
mod mime_finalize;
mod mime_getbody;
mod mime_getcontenttype;
mod mime_getheader;
mod mime_getproperty;
mod mime_getsize;
mod mime_gettransferencoding;
mod mime_initialize;
mod mime_mapencoding;
mod mime_parseaddress;
mod mime_parsedatetime;
mod mime_reversemapencoding;
mod mime_setheader;
mod mime_uniqueid;
mod mime_word_decode;
mod mime_word_encode;

use tcl_registry::model::TcllibModule;
use tcl_registry::{CommandSpec, HookTable, Placement, SpecCell, SpecSource, Surface};

static MODULE: TcllibModule = TcllibModule {
    package: "mime",
    trains: &["1.7.2"],
    core_floor: Some("8.5"),
    evidence: "mime/pkgIndex.tcl",
};

fn specs() -> Vec<CommandSpec> {
    let mut specs = vec![
        mime_buildmessage::spec(),
        mime_copymessage::spec(),
        mime_field_decode::spec(),
        mime_finalize::spec(),
        mime_getbody::spec(),
        mime_getcontenttype::spec(),
        mime_getheader::spec(),
        mime_getproperty::spec(),
        mime_getsize::spec(),
        mime_gettransferencoding::spec(),
        mime_initialize::spec(),
        mime_mapencoding::spec(),
        mime_parseaddress::spec(),
        mime_parsedatetime::spec(),
        mime_reversemapencoding::spec(),
        mime_setheader::spec(),
        mime_uniqueid::spec(),
        mime_word_decode::spec(),
        mime_word_encode::spec(),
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

/// Tcllib's `mime` package.
pub static SURFACE: Surface = Surface {
    id: "tcllib:mime",
    label: "mime",
    blurb: "The Tcllib mime package.",
    source_dir: "rust/tcl-lib-mime/src",
    specs: SpecSource::Built(specs),
    placement: Placement::Base,
    views: &[],
    hooks: &HOOKS,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: SpecCell::new(),
};
