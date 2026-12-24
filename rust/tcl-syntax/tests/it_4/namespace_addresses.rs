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

//! Comparing a root namespace address with a path, without building the path.

use tcl_core_types::ByteNamespacePath;
use tcl_dialect::TclVersion;
use tcl_syntax::naming::{NativeNameContext, NativeNameProtocol};

#[test]
fn the_comparison_agrees_with_the_built_path() {
    let addresses: [&[u8]; 12] = [
        b"",
        b"::",
        b":::",
        b"a",
        b"::a",
        b"a::",
        b"a::b",
        b"::a::b",
        b"a:::b",
        b"a:b",
        b"::a::b::c",
        b"\xff::b",
    ];
    for protocol in [
        NativeNameProtocol::C(TclVersion::V8_4),
        NativeNameProtocol::C(TclVersion::V8_6),
        NativeNameProtocol::C(TclVersion::V9_0),
        NativeNameProtocol::Jim084,
    ] {
        let build = |address: &[u8]| {
            protocol
                .namespace_address_path(NativeNameContext::root(), address)
                .ok()
        };
        let mut paths: Vec<_> = addresses
            .iter()
            .filter_map(|address| build(address))
            .collect();
        paths.push(ByteNamespacePath::root());
        for address in addresses {
            for path in &paths {
                assert_eq!(
                    protocol.root_namespace_address_is(address, path),
                    build(address).as_ref() == Some(path),
                    "{protocol:?} {address:?} {path:?}"
                );
            }
        }
    }
}
