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

//! Tests that read bundled library rows.

mod group_3 {
    use std::sync::Arc;
    use tcl_registry::{CommandRegistry, CommandSpec};

    #[test]
    fn namespace_package_context_selects_real_rows_and_declines_foreign_release() {
        super::super::install_surfaces();
        // naming.analysis.constructed-key-consumer-projections
        // docs/design/analysis/name-resolution-proofs/constructed-key-consumer-projections.md
        let mut store = CommandRegistry::build_default();
        for (name, package, surface) in [
            (
                "fixture-tools::fetch",
                "tools-runtime",
                tcl_dialect::model::SpecSurface::TCL86,
            ),
            (
                "fixture-choice::member",
                "release86-provider",
                tcl_dialect::model::SpecSurface::TCL86,
            ),
            (
                "fixture-choice::member",
                "release84-provider",
                tcl_dialect::model::SpecSurface::TCL84,
            ),
        ] {
            store.insert(CommandSpec {
                name,
                surface: Some(surface),
                required_package: Some(package),
                ..CommandSpec::DEFAULT
            });
        }
        let store = Arc::new(store);
        let context = tcl_registry::model::ingress::resolve_environment("tcl8.6")
            .default_context_registry()
            .with_command_store(Arc::clone(&store));
        let foreign = tcl_registry::model::ingress::resolve_environment("tcl8.4")
            .default_context_registry()
            .with_command_store(Arc::clone(&store));
        assert!(Arc::ptr_eq(context.commands(), foreign.commands()));
        assert_eq!(
            context
                .namespace_package_ownership()
                .package_for_namespace("fixture-tools"),
            Some("tools-runtime")
        );
        assert_eq!(
            foreign
                .namespace_package_ownership()
                .package_for_namespace("fixture-tools"),
            None
        );
        assert_eq!(
            context
                .namespace_package_ownership()
                .package_for_namespace("fixture-choice"),
            Some("release86-provider")
        );
        assert_eq!(
            foreign
                .namespace_package_ownership()
                .package_for_namespace("fixture-choice"),
            Some("release84-provider")
        );
        assert_eq!(
            context
                .namespace_package_ownership()
                .package_for_namespace("msgcat"),
            Some("msgcat")
        );
        // `::http::cookiejar` is the `cookiejar` package's class (Tcl 9.0
        // `library/cookiejar`), so the `http` namespace has no one owner.
        assert_eq!(
            context
                .namespace_package_ownership()
                .package_for_namespace("http"),
            None
        );
        assert_eq!(store.specs("fixture-tools::fetch").len(), 1);
    }
}
