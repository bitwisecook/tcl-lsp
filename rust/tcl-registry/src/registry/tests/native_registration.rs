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

//! Native registration descriptors, caches, facts and compiler rows.

use super::*;

#[test]
fn native_registration_cache_preserves_every_dialect_and_frozen_generation() {
    use crate::native_compilation::{
        NativeBodyCompilation, NativeCompilationGrammar, NativeCompilationSpec,
        NativeCompilerImplementationLookup,
    };
    use tcl_dialect::TclVersion;
    const DIRECT: NativeCompilationSpec = NativeCompilationSpec {
        grammar: NativeCompilationGrammar::NoHook,
        operation: crate::SemanticOperationId::Invoke,
        body: NativeBodyCompilation::Inherit,
    };
    const NESTED: NativeCompilerImplementationLookup = NativeCompilerImplementationLookup {
        ensemble: "::cache_fixture",
        member: "worker",
        slot: "::cache_fixture::worker",
        command: "cache_fixture",
        prepended: &["worker"],
    };
    let mut registry = CommandRegistry::from_surfaces(&[]);
    registry.insert(crate::CommandSpec {
        name: "cache_direct",
        native_compilation: Some(DIRECT),
        ..crate::CommandSpec::DEFAULT
    });
    registry.insert(crate::CommandSpec {
        name: "cache_fixture",
        native_compilation: Some(NativeCompilationSpec {
            grammar: NativeCompilationGrammar::NamedEnsembleInvocation {
                lookup: &NESTED,
                implementation_from: TclVersion::V8_5,
                hook_from: TclVersion::V8_6,
                arity: crate::Arity::exact(1),
                later_arity: None,
            },
            ..DIRECT
        }),
        ..crate::CommandSpec::DEFAULT
    });
    for version in tcl_dialect::TclVersion::ALL {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        for key in ["cache_direct", "cache_fixture::worker", "missing::worker"] {
            let expected = registry.native_compilation_for_registration_uncached(key, dialect);
            assert_eq!(
                registry.native_compilation_for_registration(key, dialect),
                expected
            );
            assert_eq!(
                registry.native_compilation_for_registration(&format!("::{key}"), dialect),
                expected
            );
            assert_eq!(
                registry.native_registration_lookup(key, dialect),
                registry.native_registration_lookup_uncached(key, dialect)
            );
        }
    }
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V9_0);
    let snapshot = registry.snapshot();
    let previous = registry.native_compilation_for_registration("cache_direct", dialect);
    assert!(previous.is_some());
    let mut replacement = registry.get("cache_direct").unwrap().clone();
    replacement.native_compilation = None;
    registry.insert(replacement);
    assert!(
        registry
            .native_compilation_for_registration("cache_direct", dialect)
            .is_none()
    );
    assert_eq!(
        snapshot
            .registry()
            .native_compilation_for_registration("cache_direct", dialect),
        previous
    );
    assert!(!Arc::ptr_eq(
        &registry.native_registrations,
        &snapshot.registry().native_registrations
    ));
}

#[test]
fn conflicting_private_registration_mappings_retain_uncertainty() {
    use crate::native_compilation::{
        NativeBodyCompilation, NativeCompilationGrammar, NativeCompilationSpec,
        NativeCompilerImplementationLookup,
    };
    const FIRST: NativeCompilerImplementationLookup = NativeCompilerImplementationLookup {
        ensemble: "::alpha",
        member: "x",
        slot: "::shared_worker",
        command: "alpha",
        prepended: &[],
    };
    const SECOND: NativeCompilerImplementationLookup = NativeCompilerImplementationLookup {
        ensemble: "::beta",
        member: "x",
        slot: "::shared_worker",
        command: "beta",
        prepended: &[],
    };
    let mut registry = CommandRegistry::from_surfaces(&[]);
    for (name, lookup) in [("alpha", &FIRST), ("beta", &SECOND)] {
        registry.insert_static(Box::leak(Box::new(crate::CommandSpec {
            name,
            arity: crate::Arity::exact(0),
            native_compilation: Some(NativeCompilationSpec {
                grammar: NativeCompilationGrammar::NamedEnsembleInvocation {
                    lookup,
                    implementation_from: tcl_dialect::TclVersion::V8_6,
                    hook_from: tcl_dialect::TclVersion::V8_6,
                    arity: crate::Arity::exact(0),
                    later_arity: None,
                },
                operation: crate::SemanticOperationId::Invoke,
                body: NativeBodyCompilation::Inherit,
            }),
            ..crate::CommandSpec::DEFAULT
        })));
    }
    let dialect = tcl_native_model::InvocationDialect::of_profile(
        tcl_dialect::DialectProfile::find("tcl8.6").unwrap(),
    );
    assert!(
        registry
            .native_compilation_for_registration("shared_worker", dialect)
            .is_none()
    );
    assert!(
        registry
            .native_registration_invocation_facts(
                crate::InvocationWords::literals("shared_worker", &[]).with_dialect(dialect)
            )
            .is_none()
    );
}

#[test]
fn native_registration_lookup_rejects_extra_root_markers() {
    let registry = CommandRegistry::from_surfaces(&[]);
    for version in tcl_dialect::TclVersion::ALL {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        for label in [
            "::::set",
            ":::::set",
            "::::tcl::info::exists",
            "::::oo::define::method",
        ] {
            assert_eq!(
                registry.native_registration_lookup(label, dialect),
                None,
                "{version:?}/{label}"
            );
        }
    }
}
