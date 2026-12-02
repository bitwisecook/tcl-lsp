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

#[test]
fn platform_bindings_require_the_selected_native_ambient_profile() {
    super::install_surfaces();
    for (profile_name, commands) in [
        ("f5-irules", &["::HTTP2::header"][..]),
        (
            "f5-tmsh",
            &["::tmsh::create", "::tmsh::list", "::tmsh::log"][..],
        ),
    ] {
        let owner = tcl_registry::model::ingress::static_context_for(profile_name);
        let registry = owner.commands();
        let profile = registry.profile().expect("selected platform profile");
        let dialect = tcl_native_model::InvocationDialect::of_profile(profile);
        let semantics = registry.effective_semantics_for_dialect(dialect);
        for command in commands {
            assert!(
                semantics.binding_names().contains(*command),
                "{profile_name}: {command}"
            );
        }
        assert!(!semantics.binding_names().contains("::snit::type"));
        let other = registry.effective_semantics_for_dialect(
            tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6),
        );
        for command in commands {
            assert!(
                !other.binding_names().contains(*command),
                "foreign profile: {command}"
            );
        }
    }
}

#[test]
fn load_iapps_dialect() {
    super::install_surfaces();
    let mut reg = tcl_registry::registry::CommandRegistry::build_default();
    reg.load_surface(tcl_dialect::model::SurfaceLayer::Package("iapps"));
    assert!(reg.len() > 100);
}
