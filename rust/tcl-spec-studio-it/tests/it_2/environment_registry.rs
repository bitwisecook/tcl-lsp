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

//! The studio's dialect store is the registry's own generation store.

use tcl_spec_studio::environment::store_for_dialect;

/// The generation store is the very allocation the name-keyed cache
/// publishes, so nothing the studio browses moves.
#[test]
fn the_generation_store_is_the_cached_one() {
    crate::install_surfaces();
    for name in ["spectcl", "tcl9.0", "f5-irules"] {
        assert!(std::ptr::eq(
            store_for_dialect(name),
            tcl_registry::model::ingress::static_context_for(name)
                .commands()
                .as_ref()
        ));
    }
}
