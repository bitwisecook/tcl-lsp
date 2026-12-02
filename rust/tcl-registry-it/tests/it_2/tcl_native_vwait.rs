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

use tcl_registry::ArgRole;

#[test]
fn original_vwait_owned_registry_roles_do_not_retag_option_values() {
    super::install_surfaces();
    // Implementation contract: naming.event.original-vwait-operand-boundaries
    // docs/design/analysis/name-resolution-proofs/event-original-vwait-operand-boundaries.md
    for profile in ["tcl9.0", "tcl9.1"] {
        let owner = tcl_registry::model::ingress::static_context_for(profile);
        let selected = owner
            .commands()
            .resolve_invocation(
                "vwait",
                &["-timeout", "5", "-variable", "::N::x", "--", "bare"],
                None,
            )
            .unwrap()
            .facts();
        let names = selected
            .arg_roles
            .into_iter()
            .filter(|(_, role)| *role == ArgRole::VarWrite)
            .collect::<Vec<_>>();
        assert!(selected.arg_roles_complete, "{profile}");
        assert_eq!(
            names,
            vec![(3, ArgRole::VarWrite), (5, ArgRole::VarWrite)],
            "{profile}"
        );
    }
    let owner = tcl_registry::model::ingress::static_context_for("jim");
    let selected = owner
        .commands()
        .resolve_invocation("vwait", &["-signal", "::N::x", "break"], None)
        .unwrap()
        .facts();
    assert_eq!(
        selected.arg_roles,
        vec![(1, ArgRole::VarWrite), (2, ArgRole::Body)]
    );
    assert!(selected.arg_roles_complete);
}
