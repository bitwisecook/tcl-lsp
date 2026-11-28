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

//! Moved from `tcl-compiler/src/command_binding/namespace_context.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_names::namespace::SourceNamespaceKey;

#[test]
fn original_native_root_requires_the_actual_entry_incarnation() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let (_owner, entry) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let namespace = SourceNamespaceKey::from_native_entry(&entry).unwrap();
    assert!(namespace.is_native_root_in_entry(&entry));
    assert!(!SourceNamespaceKey::authored("::").is_native_root_in_entry(&entry));
    let (_other_owner, other) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    assert!(!namespace.is_native_root_in_entry(&other));
}
