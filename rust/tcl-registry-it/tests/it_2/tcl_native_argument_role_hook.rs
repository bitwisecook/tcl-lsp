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

use tcl_registry::CommandRegistry;
use tcl_registry::native_argument_role_hook::*;

#[test]
fn a_shipped_hook_is_found_on_the_surface_that_ships_its_command() {
    super::install_surfaces();
    // `when` is the iRules pack's own; the default registry has no such
    // command, and `binary scan` is in it.
    assert!(CommandRegistry::build_default().get("when").is_none());
    for (id, found) in [
        ("when::arg_role_count_resolver", true),
        ("binary::scan::arg_role_count_resolver", true),
        ("when::arg_role_layout_resolver", false),
        ("no_such_command::arg_role_count_resolver", false),
    ] {
        assert_eq!(
            matches!(
                shipped_native_argument_role_hook(id),
                Some(NativeArgumentRoleHook::Count(_))
            ),
            found,
            "{id}"
        );
    }
}
#[test]
fn native_role_ids_keep_qualified_command_precedence_over_members() {
    super::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    assert!(matches!(
        registry.native_argument_role_hook("trace::variable::arg_role_count_resolver"),
        Some(NativeArgumentRoleHook::Count(_))
    ));
    assert!(matches!(
        registry.native_argument_role_hook("unset::arg_role_layout_resolver"),
        Some(NativeArgumentRoleHook::Layout(_))
    ));
    for id in [
        "trace::variable::",
        "trace::variable::unknown",
        "trace::unknown::arg_role_count_resolver",
        "::arg_role_count_resolver",
    ] {
        assert!(registry.native_argument_role_hook(id).is_none(), "{id}");
    }
    let mut exact = registry.get("list").unwrap().clone();
    exact.name = "trace::variable";
    exact.arg_role_count_resolver = None;
    registry.insert(exact);
    assert!(
        registry
            .native_argument_role_hook("trace::variable::arg_role_count_resolver")
            .is_none()
    );
}
