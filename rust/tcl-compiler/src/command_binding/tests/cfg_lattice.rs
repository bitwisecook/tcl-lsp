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

//! The flow-sensitive lattice: baselines, renames, destroys, redefinitions and exception edges.

use super::*;

#[test]
fn catalogue_baseline_retains_rootability_and_exact_descriptor_coordinates() {
    let mut registry = CommandRegistry::build_default();
    assert!(registry.get("my").is_some());
    assert!(registry.get("::my").is_none());
    assert_eq!(default_binding("::my", &registry).kind, BindingKind::Opaque);
    for label in ["expr", "::expr"] {
        assert_eq!(default_binding(label, &registry).kind, BindingKind::Builtin);
    }
    for label in [":expr", "::::expr", "::missing", "::"] {
        assert_eq!(default_binding(label, &registry).kind, BindingKind::Opaque);
    }
    let mut rooted = registry.get_exact("expr").unwrap().clone();
    rooted.name = "::my";
    registry.insert(rooted);
    assert_eq!(
        default_binding("::my", &registry).kind,
        BindingKind::Builtin
    );
}
