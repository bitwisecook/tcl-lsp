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

//! Original Jim `GetEnum` windows from the pinned native producer.
use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

#[test]
fn original_static_option_facade_keeps_jim_counted_enum_currency() {
    crate::install_surfaces();
    // Native proof: naming.interpreter.selector-and-property-index-currency
    // docs/design/analysis/name-resolution-proofs/interpreter-selector-and-property-index-currency.md
    let _backend = crate::fixture::core(
        tcl_registry::model::ingress::resolve_environment("jim").unit_profile(),
    );
    let original = Value::new_native_string_bytes(b"provide\0x".as_slice());
    assert!(original.native_index_cache().is_none());
    assert_eq!(
        original.resident_string_bytes().unwrap().as_ref(),
        b"provide\0x"
    );

    let _prefix = Value::new_native_string_bytes(b"pro".as_slice());
}
