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

//! Moved from `tcl-compiler/src/command_binding/original_command_mutation.rs` (item 264a): these tests read the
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
fn original_command_move_retains_the_allocation_in_a_complete_normal_world() {
    crate::install_surfaces();
    // Implementation contract: naming.command.original-occupied-mutation-transfer
    // docs/design/analysis/name-resolution-proofs/original-occupied-mutation-transfer.md
    for version in tcl_dialect::TclVersion::ALL {
        let source = "proc P {} {}; rename P Q";
        let bindings = analyse(source, version);
        let completed = bindings
            .original_completed_command_world()
            .unwrap_or_else(|| panic!("{}", version.dialect_profile_name()));
        let entries = completed.declarations().collect::<Vec<_>>();
        let [entry] = entries.as_slice() else {
            panic!("one moved source publication")
        };
        assert_eq!(entry.slot().simple.as_bytes(), b"Q");
        assert_eq!(entry.declaration_site().offset, 0);
        assert_eq!(entry.definition().unwrap().allocation().site.offset, 0);
    }
}

#[test]
fn original_byte_command_move_keeps_the_original_definition_and_complete_world() {
    crate::install_surfaces();
    // Implementation contract: naming.command.original-byte-rename-transition
    // docs/design/analysis/name-resolution-proofs/command-original-byte-rename-transition.md
    for version in tcl_dialect::TclVersion::ALL {
        let source = r"proc P\uD800 {} {}; rename P\uD800 Q\uD801";
        let bindings = analyse(source, version);
        let completed = bindings
            .original_completed_command_world()
            .unwrap_or_else(|| panic!("{}", version.dialect_profile_name()));
        let entries = completed.declarations().collect::<Vec<_>>();
        let [entry] = entries.as_slice() else {
            panic!("one moved opaque publication")
        };
        assert_eq!(entry.slot().simple.as_bytes(), b"Q\xed\xa0\x81");
        assert_eq!(entry.declaration_site().offset, 0);
        assert_eq!(entry.definition().unwrap().allocation().site.offset, 0);
        assert_eq!(entry.name_input().bytes(), b"Q\xed\xa0\x81");
    }
}

#[test]
fn original_imported_command_move_keeps_the_wrapper_and_direct_origin() {
    crate::install_surfaces();
    // Implementation contract: naming.command.original-occupied-mutation-transfer
    // docs/design/analysis/name-resolution-proofs/original-occupied-mutation-transfer.md
    for version in tcl_dialect::TclVersion::ALL {
        let source = r"rename auto_import savedPrelude; namespace eval A {proc p\uD800 {} {}; namespace export p\uD800}; namespace eval B {namespace import ::A::*; rename p\uD800 moved}; set checkpoint READY";
        let bindings = analyse(source, version);
        let completed = bindings
            .original_completed_command_world()
            .unwrap_or_else(|| panic!("{}", version.dialect_profile_name()));
        let publications = completed.declarations().collect::<Vec<_>>();
        let imports = publications
            .iter()
            .filter(|publication| {
                publication.kind()
                    == tcl_compiler::command_binding::OriginalCommandPublicationKind::Imported
            })
            .collect::<Vec<_>>();
        let [imported] = imports.as_slice() else {
            panic!("one moved import");
        };
        assert_eq!(imported.slot().simple.as_bytes(), b"moved");
        assert_eq!(
            imported
                .slot()
                .namespace
                .as_segments()
                .iter()
                .map(tcl_core_types::NameBytes::as_bytes)
                .collect::<Vec<_>>(),
            vec![b"B".as_slice()]
        );
        let origin = imported.imported_origin().unwrap();
        let source = publications
            .iter()
            .find(|publication| {
                publication.kind()
                    == tcl_compiler::command_binding::OriginalCommandPublicationKind::Procedure
                    && publication.declaration_site() == origin
            })
            .unwrap();
        assert_eq!(source.slot().simple.as_bytes(), b"p\xed\xa0\x80");
        assert_eq!(imported.definition().unwrap(), source.definition().unwrap());
    }
}

#[test]
fn original_imported_command_move_keeps_origin_and_observer_barriers() {
    crate::install_surfaces();
    // Implementation contract: naming.command.original-occupied-mutation-transfer
    // docs/design/analysis/name-resolution-proofs/original-occupied-mutation-transfer.md
    for version in tcl_dialect::TclVersion::ALL {
        for body in [
            r"proc moved {} {}; rename p\uD800 moved",
            r"trace add command p\uD800 rename {list}; rename p\uD800 moved",
            r"rename p\uD800 {}",
        ] {
            let source = format!(
                r"rename auto_import savedPrelude; namespace eval A {{proc p\uD800 {{}} {{}}; namespace export p\uD800}}; namespace eval B {{namespace import ::A::*; {body}}}"
            );
            assert!(
                analyse(&source, version)
                    .original_completed_command_world()
                    .is_none(),
                "{}: {body}",
                version.dialect_profile_name()
            );
        }
    }
}

#[test]
fn deleting_an_unobserved_procedure_keeps_the_complete_normal_world() {
    crate::install_surfaces();
    // Every release: `proc P {} {}; rename P {}; P` raises
    // `invalid command name "P"`, and no other command changes.
    for version in tcl_dialect::TclVersion::ALL {
        let bindings = analyse("proc P {} {}; proc Q {} {}; rename P {}", version);
        let completed = bindings
            .original_completed_command_world()
            .unwrap_or_else(|| panic!("{}", version.dialect_profile_name()));
        let names = completed
            .declarations()
            .map(|entry| entry.slot().simple.as_bytes().to_vec())
            .collect::<Vec<_>>();
        assert_eq!(names, [b"Q".to_vec()], "{}", version.dialect_profile_name());
    }
}

#[test]
fn original_command_move_does_not_close_missing_occupied_or_observed_targets() {
    crate::install_surfaces();
    // Implementation contract: naming.command.original-occupied-mutation-transfer
    // docs/design/analysis/name-resolution-proofs/original-occupied-mutation-transfer.md
    for version in tcl_dialect::TclVersion::ALL {
        for source in [
            "rename absent Q",
            "proc P {} {}; proc Q {} {}; rename P Q",
            "proc P {} {}; trace add command P rename {list}; rename P Q",
            "proc P {} {}; trace add command P delete {list}; rename P {}",
            "rename set {}",
        ] {
            let bindings = analyse(source, version);
            assert!(
                bindings.original_completed_command_world().is_none(),
                "{}: {source}",
                version.dialect_profile_name()
            );
        }
    }
}

#[test]
fn a_deleted_builtin_is_absent_for_diagnostics_only() {
    crate::install_surfaces();
    // tclsh 8.4-9.1: `rename puts {}; puts x` raises
    // `invalid command name "puts"`.
    for version in tcl_dialect::TclVersion::ALL {
        let source = "rename puts {}\nputs x\n";
        let bindings = analyse(source, version);
        let at = u32::try_from(source.find("\nputs").unwrap() + 1).unwrap();
        assert_eq!(
            bindings.diagnostic_slot_presence_at(at),
            tcl_compiler::command_binding::SourceCommandSlotPresence::absent(),
            "{}",
            version.dialect_profile_name()
        );
        assert!(bindings.original_completed_command_world().is_none());
    }
}
