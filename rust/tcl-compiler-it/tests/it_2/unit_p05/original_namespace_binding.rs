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

//! Moved from `tcl-compiler/src/command_binding/original_namespace_binding.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

fn analyse(
    source: &str,
    version: tcl_dialect::TclVersion,
) -> tcl_compiler::command_binding::SourceCommandBindings {
    let registry =
        tcl_registry::model::ingress::static_context_for(version.dialect_profile_name()).commands();
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
    tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    )
}

#[test]
fn original_namespace_import_and_forget_keep_actual_origin_with_closed_prelude() {
    crate::install_surfaces();
    // Implementation contract: naming.namespace.original-quiet-pattern-completion
    // docs/design/analysis/name-resolution-proofs/namespace-original-quiet-pattern-completion.md
    // Native question: naming.namespace.source-import-token-lifetime
    // docs/design/analysis/name-resolution-proofs/namespace-source-import-token-lifetime.md
    for version in tcl_dialect::TclVersion::ALL {
        let source = r"rename auto_import savedPrelude; namespace eval A {proc p\uD800 {} {}; proc p\uD801 {} {}; namespace export p\uD800 p\uD801}; namespace eval B {namespace import ::A::*; rename p\uD800 moved; namespace forget ::A::p\uD800}; set checkpoint READY";
        let bindings = analyse(source, version);
        let world = bindings
            .original_completed_command_world()
            .unwrap_or_else(|| panic!("{}", version.dialect_profile_name()));
        let publications = world.declarations().collect::<Vec<_>>();
        let imports = publications
            .iter()
            .filter(|publication| {
                publication.kind()
                    == tcl_compiler::command_binding::OriginalCommandPublicationKind::Imported
            })
            .collect::<Vec<_>>();
        let [imported] = imports.as_slice() else {
            panic!("{version:?}: one surviving distinct import")
        };
        assert_eq!(imported.slot().simple.as_bytes(), b"p\xed\xa0\x81");
        let origin = imported.imported_origin().unwrap();
        assert!(
            publications
                .iter()
                .any(|source| source.declaration_site() == origin
                    && source.slot().simple.as_bytes() == b"p\xed\xa0\x81")
        );
    }
}

#[test]
fn original_namespace_import_completion_requires_closed_prelude_and_destinations() {
    crate::install_surfaces();
    // Implementation contract: naming.namespace.original-quiet-pattern-completion
    // docs/design/analysis/name-resolution-proofs/namespace-original-quiet-pattern-completion.md
    // Native question: naming.namespace.source-pattern-options-and-errors
    // docs/design/analysis/name-resolution-proofs/namespace-source-pattern-options-and-errors.md
    for version in tcl_dialect::TclVersion::ALL {
        for source in [
            "namespace eval A {proc p {} {}; namespace export p}; namespace eval B {namespace import ::A::p}",
            "rename auto_import savedPrelude; namespace eval A {proc p {} {}; namespace export p}; namespace eval B {proc p {} {}; namespace import -force ::A::p}",
            "rename auto_import savedPrelude; namespace eval A {namespace import ::A::p}",
            "namespace export ::A::p",
        ] {
            assert!(
                analyse(source, version)
                    .original_completed_command_world()
                    .is_none(),
                "{version:?}: {source}"
            );
        }
    }
}

#[test]
fn original_namespace_export_storage_keeps_exact_opaque_units() {
    crate::install_surfaces();
    // Implementation contract: naming.namespace.original-byte-pattern-transfers
    // docs/design/analysis/name-resolution-proofs/namespace-original-byte-pattern-transfers.md
    // Native question: naming.namespace.source-export-filter-units
    // docs/design/analysis/name-resolution-proofs/namespace-source-export-filter-units.md
    for version in tcl_dialect::TclVersion::ALL {
        let source = r"namespace eval A {proc p\uD800 {} {}; proc p\uD801 {} {}; namespace export p\uD800}; namespace import ::A::*; p\uD800; p\uD801";
        let bindings = analyse(source, version);
        let exported = bindings.invocation_at_source(
            "",
            u32::try_from(source.rfind(r"p\uD800").unwrap()).unwrap(),
        );
        assert!(
            exported.proved_target().is_some(),
            "{}: the exported unit is imported",
            version.dialect_profile_name()
        );
        let unexported = bindings.invocation_at_source(
            "",
            u32::try_from(source.rfind(r"p\uD801").unwrap()).unwrap(),
        );
        assert!(
            unexported.proved_target().is_none(),
            "{}: the neighbouring unit is not exported",
            version.dialect_profile_name()
        );
    }
}
