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

use super::*;
use tcl_syntax::scalar_getter::NativeScalarCache;

#[test]
fn original_arithmetic_pure_context_keeps_the_existing_cached_header_guard() {
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // The explicit pure policy issues no VM scope. It still checks the
    // original Value header before accepting its descriptive cached number.
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
    let original =
        Value::from_native_scalar_cache(NativeScalarCache::Number(Number::Int(6)), None, dialect)
            .unwrap();
    assert_eq!(
        crate::expr::arith_in(
            dialect,
            tcl_syntax::expr::BinOp::Add,
            &original,
            &Value::int(18)
        )
        .unwrap()
        .as_int()
        .unwrap(),
        24
    );
    let held = original.native_lifetime_lease();
    drop(original);
    let expected = held
        .value()
        .original_native_header_currentness()
        .unwrap_err();
    let result = crate::expr::arith_in(
        dialect,
        tcl_syntax::expr::BinOp::Add,
        held.value(),
        &Value::int(18),
    );
    assert!(matches!(result.unwrap_err(),
            crate::error::TclError::Host(crate::error::TclHostFailure::ValueAccess(actual))
            if actual == expected));
    assert!(held.value().native_scalar_cache().is_none());
}
