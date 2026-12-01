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

#[test]
fn empty_root_join_closes_methods_without_a_container_cache() {
    use tcl_registry::native_result::NativeListMethodProvider::EmptyListRoot;
    let empty = StoredNativeRepresentation::ReadOnlyListMethodProvider(EmptyListRoot);
    let list = StoredNativeRepresentation::Known(tcl_syntax::value::ValueRepresentation::List);
    for joined in [empty.joined(&list), list.joined(&empty)] {
        let joined = joined.unwrap();
        assert_eq!(joined, empty);
        assert_eq!(
            joined.representation(),
            tcl_syntax::value::ValueRepresentation::Unknown
        );
        assert!(joined.container_alternatives().is_none());
        assert!(!EmptyListRoot.world_is_closed_for(
            tcl_registry::list_object_methods::NativeListMethod::StringAccess
        ));
        assert!(!EmptyListRoot.length_is_read_only());
    }
    assert!(
        empty
            .joined(&StoredNativeRepresentation::Known(
                tcl_syntax::value::ValueRepresentation::Dict
            ))
            .is_none()
    );
}
