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
use tcl_registry::ObjectDispatchLayer;
use tcl_registry::definer::DefinitionReceiver;
use tcl_registry::native_tcloo_bootstrap::NativeClassFactoryConstructor;
use tcl_registry::native_tcloo_registration::{compilation, definition_identity};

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

#[test]
fn private_dispatch_registration_keeps_null_hooks_separate_from_helper_compilers() {
    crate::install_surfaces();
    // Native proof: naming.tcloo.private-dispatch-null-compiler
    // docs/design/analysis/name-resolution-proofs/private-dispatch-null-compiler.md
    let registry = tcl_registry::CommandRegistry::build_default();
    for version in TclVersion::ALL {
        let dialect = InvocationDialect::for_version(version);
        for (identity, first) in [("my", TclVersion::V8_6), ("myclass", TclVersion::V9_0)] {
            let descriptor = registry.native_compilation_for_registration(identity, dialect);
            assert_eq!(
                descriptor.is_some(),
                version >= first,
                "{version:?}/{identity}"
            );
            if let Some(descriptor) = descriptor {
                assert_eq!(descriptor.compiler_hook_presence(dialect), Some(false));
            }
        }
        for helper in ["next", "nextto", "self"] {
            assert_eq!(compilation(helper, dialect), None, "{version:?}/{helper}");
        }
    }
    let jim = InvocationDialect::of_point(tcl_dialect::model::DialectPoint::canonical(
        tcl_dialect::model::Release::JIM_0_84,
    ));
    assert_eq!(compilation("my", jim), None);
    let mut unknown = InvocationDialect::for_version(TclVersion::V9_1);
    unknown.native_family = None;
    assert_eq!(compilation("my", unknown), None);
    assert_eq!(
        compilation(
            "replacement::my",
            InvocationDialect::for_version(TclVersion::V9_1)
        ),
        None
    );
}

#[test]
fn definition_registration_absence_requires_exact_native_context_and_release() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    for version in TclVersion::ALL {
        let dialect = InvocationDialect::for_version(version);
        let method = compilation("oo::define::method", dialect);
        assert_eq!(method.is_some(), version >= TclVersion::V8_6);
        assert_eq!(
            registry.native_compilation_for_registration("oo::define::method", dialect),
            method
        );
        if let Some(method) = method {
            assert_eq!(method.compiler_hook_presence(dialect), Some(false));
            assert_eq!(
                definition_identity("method", ObjectDispatchLayer::Class, dialect),
                Some("oo::define::method")
            );
            assert_eq!(
                definition_identity("method", ObjectDispatchLayer::Object, dialect),
                Some("oo::objdefine::method")
            );
        }
        assert_eq!(
            compilation("oo::UnknownDefinition", dialect).is_some(),
            version >= TclVersion::V8_6
        );
        assert_eq!(compilation("method", dialect), None);
        assert_eq!(compilation("oo::define::not_registered", dialect), None);
        for hook in [
            "oo::Helpers::next",
            "oo::Helpers::nextto",
            "oo::Helpers::self",
        ] {
            assert_eq!(compilation(hook, dialect), None);
        }
        assert_eq!(
            compilation("oo::define::classmethod", dialect).is_some(),
            version >= TclVersion::V9_0
        );
        assert_eq!(compilation("oo::objdefine::constructor", dialect), None);
    }
    for name in ["jim", "f5-irules"] {
        if let Some(profile) = tcl_dialect::DialectProfile::find(name) {
            assert_eq!(
                compilation("oo::define::method", InvocationDialect::of_profile(profile)),
                None
            );
            assert_eq!(
                compilation(
                    "oo::UnknownDefinition",
                    InvocationDialect::of_profile(profile)
                ),
                None
            );
        }
    }
}
