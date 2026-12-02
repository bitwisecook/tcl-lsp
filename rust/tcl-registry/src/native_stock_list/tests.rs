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
use tcl_native_model::InvocationDialect;

#[test]
fn object_length_dispatch_requires_actual_storage_and_distinct_logical_origin() {
    use NativeObjectLengthAction as Action;
    use NativeStockListInputClass as Class;
    for version in TclVersion::ALL {
        let protocol = InvocationDialect::for_version(version)
            .native_object_length_protocol()
            .unwrap();
        assert_eq!(protocol.logical_provider(), None);
        assert_eq!(
            protocol.action(Class::List, false),
            Some(Action::CachedList)
        );
        assert_eq!(
            protocol.action(Class::Numeric, false),
            Some(if version >= TclVersion::V9_0 {
                Action::Constant(1)
            } else {
                Action::ConvertToList
            })
        );
        assert_eq!(
            protocol.action(Class::ByteArray, false),
            Some(Action::ConvertToList)
        );
        assert_eq!(
            protocol.action(Class::ByteArray, true),
            Some(if version >= TclVersion::V8_5 {
                Action::Constant(0)
            } else {
                Action::ConvertToList
            })
        );
        assert_eq!(protocol.action(Class::Unknown, false), None);
        // `llength` of a script `eval` compiled, an `expr` operand or a regexp
        // pattern converts its string, as tclsh 8.4.20-9.1.0 does.
        assert_eq!(
            protocol.action(Class::CompiledCache, false),
            Some(Action::ConvertToList)
        );
    }
    let logical = InvocationDialect::of_profile(tcl_dialect::DialectProfile::irules());
    assert_eq!(logical.native_object_length_protocol(), None);
    assert_eq!(logical.object_length_protocol(None), None);
    let provider = LogicalListLengthProvider::Tcl84CoreSimulation;
    let protocol = logical.object_length_protocol(Some(provider)).unwrap();
    assert_eq!(protocol.logical_provider(), Some(provider));
    assert_eq!(
        protocol.action(Class::Numeric, false),
        Some(Action::ConvertToList)
    );
}

#[test]
fn legacy_descriptor_length_route_does_not_issue_stock_cache_evidence() {
    use NativeStockListInputClass as Class;
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let dialect = tcl_native_model::InvocationDialect::of_profile(
            crate::model::ingress::resolve_environment(profile).unit_profile(),
        );
        let engine = dialect.native_object_length_protocol().unwrap();
        assert_eq!(
            engine.action(Class::LegacyExtension, false),
            Some(NativeObjectLengthAction::ConvertToList)
        );
        assert_eq!(engine.action(Class::Unknown, false), None);
        let stock = NativeStockListLengthProtocol {
            argument: 1,
            engine,
        };
        assert_eq!(
            stock.normal_cache_disposition(Class::LegacyExtension, Some(b"one two")),
            None
        );
    }
}
