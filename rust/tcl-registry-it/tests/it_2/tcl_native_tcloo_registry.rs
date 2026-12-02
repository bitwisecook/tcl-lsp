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

use tcl_dialect::TclVersion;
use tcl_native_model::InvocationDialect;
use tcl_registry::definer::DefinitionReceiver;
use tcl_registry::native_tcloo_bootstrap::NativeClassFactoryConstructor;

#[test]
fn original_configurable_bootstrap_roles_require_selected_stock_release() {
    crate::install_surfaces();
    // Implementation contract: naming.tcloo.original-configurable-factory-support
    // docs/design/analysis/name-resolution-proofs/tcloo-original-configurable-factory-support.md
    let registry = tcl_registry::CommandRegistry::build_default();
    for version in TclVersion::ALL {
        let dialect = InvocationDialect::for_version(version);
        let ordinary = registry.native_class_factory_recipe(
            "::oo::class",
            dialect,
            tcl_dialect::model::InvocationRealm::default(),
        );
        assert_eq!(ordinary.is_some(), version >= TclVersion::V8_6);
        let configurable = registry.native_class_factory_recipe(
            "::oo::configurable",
            dialect,
            tcl_dialect::model::InvocationRealm::default(),
        );
        assert_eq!(configurable.is_some(), version >= TclVersion::V9_0);
        if let Some(recipe) = configurable {
            assert_eq!(
                recipe.constructor(),
                NativeClassFactoryConstructor::ConfigurableThenClassDefinition
            );
            let support = recipe.support().unwrap();
            assert!(support.own_constructor_absent() && support.own_destructor_absent());
            assert_eq!(support.superclass(), "::oo::object");
            assert_eq!(
                support.definition_namespace(DefinitionReceiver::Instance),
                "::oo::configuresupport::configurableclass"
            );
            assert_eq!(
                support.definition_path(DefinitionReceiver::Instance),
                &["::oo::define"]
            );
            assert_eq!(
                support.definition_namespace(DefinitionReceiver::Class),
                "::oo::configuresupport::configurableobject"
            );
            assert_eq!(
                support.definition_path(DefinitionReceiver::Class),
                &["::oo::objdefine"]
            );
        }
        assert!(
            registry
                .native_class_factory_recipe(
                    "oo::abstract",
                    dialect,
                    tcl_dialect::model::InvocationRealm::default()
                )
                .is_none()
        );
    }
}
