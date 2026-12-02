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

//! Tcllib `base32::hex` command surface.

mod base32;

use tcl_registry::model::TcllibModule;
use tcl_registry::{CommandSpec, HookTable, Placement, SpecCell, SpecSource, Surface};

static MODULE: TcllibModule = TcllibModule {
    package: "base32::hex",
    trains: &["0.2"],
    core_floor: Some("8.5"),
    evidence: "base32/pkgIndex.tcl",
};

fn specs() -> Vec<CommandSpec> {
    let mut specs = base32::specs();

    for spec in &mut specs {
        spec.required_package.get_or_insert(MODULE.package);
        spec.surface
            .get_or_insert_with(|| MODULE.core_floor_surface());
    }
    specs
}

use tcl_cmd_core::base32::Alphabet;
use tcl_registry::value_transfer::{CommandSemantics, NativeEvalId, base32::Base32Semantics};

static BASE32_HEX_ENCODE: Base32Semantics =
    Base32Semantics::new(NativeEvalId::Base32HexEncode, Alphabet::ExtendedHex, false);
static BASE32_HEX_DECODE: Base32Semantics =
    Base32Semantics::new(NativeEvalId::Base32HexDecode, Alphabet::ExtendedHex, true);

fn native_transfer(id: NativeEvalId) -> Option<&'static dyn CommandSemantics> {
    match id {
        NativeEvalId::Base32HexEncode => Some(&BASE32_HEX_ENCODE),
        NativeEvalId::Base32HexDecode => Some(&BASE32_HEX_DECODE),
        _ => None,
    }
}

static HOOKS: HookTable = HookTable {
    library: Some(&MODULE),
    native_transfer: Some(native_transfer),
    ..HookTable::EMPTY
};

/// Tcllib's `base32::hex` package.
pub static SURFACE: Surface = Surface {
    id: "tcllib:base32::hex",
    label: "base32::hex",
    blurb: "The Tcllib base32::hex package.",
    source_dir: "rust/tcl-lib-base32-hex/src",
    specs: SpecSource::Built(specs),
    placement: Placement::Base,
    views: &[],
    hooks: &HOOKS,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: SpecCell::new(),
};
