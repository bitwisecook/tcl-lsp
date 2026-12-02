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

#[test]
fn native_root_factory_descriptor_uses_actual_axes() {
    super::install_surfaces();
    let older_profile = tcl_dialect::DialectProfile::find("tcl8.4").unwrap();
    let shipped = CommandRegistry::build_default();
    let factory = shipped.get("oo::class").expect("shipped root factory");
    let physically_projected = shipped.project_for_profile(older_profile);
    let mut registry = shipped.project_for_profile(older_profile);
    registry.insert_static(factory);
    for (version, admitted) in [
        (tcl_dialect::TclVersion::V8_4, false),
        (tcl_dialect::TclVersion::V8_6, true),
        (tcl_dialect::TclVersion::V9_0, true),
        (tcl_dialect::TclVersion::V9_1, true),
    ] {
        assert_eq!(
            registry
                .native_default_construction_grammar(
                    "oo::class",
                    tcl_native_model::InvocationDialect::for_version(version),
                    tcl_dialect::model::InvocationRealm::RuleLoader,
                )
                .is_some(),
            admitted,
            "the editor's older profile cannot replace the actual factory release",
        );
    }
    assert!(registry.default_construction_grammar("oo::class").is_none());
    for version in [
        tcl_dialect::TclVersion::V8_6,
        tcl_dialect::TclVersion::V9_0,
        tcl_dialect::TclVersion::V9_1,
    ] {
        assert!(
            physically_projected
                .native_default_construction_grammar(
                    "oo::class",
                    tcl_native_model::InvocationDialect::for_version(version),
                    tcl_dialect::model::InvocationRealm::RuleLoader,
                )
                .is_none(),
            "actual axes cannot restore metadata removed by physical projection"
        );
    }
    let jim = tcl_native_model::InvocationDialect::of_point(
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
    );
    assert!(
        registry
            .native_default_construction_grammar(
                "oo::class",
                jim,
                tcl_dialect::model::InvocationRealm::RuleLoader,
            )
            .is_none()
    );
}
