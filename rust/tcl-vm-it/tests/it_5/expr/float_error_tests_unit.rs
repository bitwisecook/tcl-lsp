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

//! Actual C8.4 reached normalization using complete independent host facts.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;
use tcl_syntax::scalar_getter::NativeScalarCache;

#[test]
fn c84_cached_resident_double_normalizes_without_fresh_c_call() {
    crate::install_surfaces();
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_4);
    let _vm = crate::fixture::core(tcl_vm::test_support::profile("tcl8.4"));
    // Cached conversion still needs the actual ABI receipt. This provider
    // refuses fresh primitives; queries() counts only reached state reads.
    let original = Value::from_native_scalar_cache(
        NativeScalarCache::Number(Number::Double(1.0)),
        None,
        dialect,
    )
    .unwrap();
    let protocol = dialect.native_string_protocol().unwrap();
    let resident = original.native_string_bytes(protocol).unwrap();
    assert_eq!(
        original.resident_string_bytes().unwrap().as_ref(),
        resident.as_ref()
    );
}
