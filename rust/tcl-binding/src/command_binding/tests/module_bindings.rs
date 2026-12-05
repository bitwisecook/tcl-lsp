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

//! The may-state: copy-on-write forks, procedure deltas, embedded heads and namespace resolution.

use super::*;

#[test]
fn namespace_resolution_projection_preserves_written_runs_and_constructed_colons() {
    for (pattern, expected) in [
        ("::source:::tail", ":::::tail"),
        ("::source::a:b", ":::::a:b"),
        ("::source::", ":::::"),
    ] {
        let transition = NamespaceTransition::Forget {
            namespace: tcl_registry::NamespaceTransitionTarget::Current,
            patterns: vec![TransitionSubject::Literal(pattern.to_owned())],
        };
        let mut rebound = std::collections::HashSet::new();
        let mut changed = false;
        let mut opaque = std::collections::HashSet::new();
        assert!(collect_namespace_resolution(
            &transition,
            Some(":::"),
            &mut rebound,
            &mut changed,
            &mut opaque,
        ));
        assert!(changed);
        assert!(opaque.is_empty());
        assert_eq!(
            rebound,
            std::collections::HashSet::from([expected.to_owned()])
        );
    }
}
