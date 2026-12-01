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

//! Moved from `tcl-compiler/src/analyser/original_definer.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::Analyser;

use tcl_compiler::analyser::types::AnalysisResult;
use tcl_compiler::analyser::*;
use tcl_compiler::command_binding::OriginalSourceClassDeclaration;
use tcl_lexer::SourceMap;
use tcl_lexer::Token;
use tcl_registry::definer::DefinitionBodyGrammar;
use tcl_registry::definer::DefinitionDispatcher;
use tcl_registry::definer::DefinitionShape;

#[test]
fn counted_class_nonempty_original_bodies_retain_only_source_geometry() {
    crate::install_surfaces();
    for body in [
        "{method m {} {return body}}",
        "{superclass Parent; method m {} {}}",
        "{if 1 {error nope}}",
        "\"method m {} {}\"",
        "method",
    ] {
        let source = format!("oo::class create C\\uD800 {body}");
        let analysis = Analyser::new().analyse(&source, "tcl8.6");
        assert_eq!(
            analysis.original_counted_class_metadata.len(),
            1,
            "{source}"
        );
        let record = &analysis.original_counted_class_metadata[0];
        assert_eq!(record.name_input().bytes(), b"C\xed\xa0\x80");
        assert_eq!(
            record
                .metadata()
                .body()
                .original_container()
                .try_text()
                .unwrap(),
            body
        );
        assert!(analysis.original_class_declarations().next().is_none());
        assert!(analysis.all_classes.is_empty());
    }
}

#[test]
fn counted_class_dynamic_and_expanded_bodies_stay_unavailable() {
    crate::install_surfaces();
    for source in [
        "oo::class create C\\uD800 $body",
        "oo::class create C\\uD800 \"method $name {} {}\"",
        "oo::class create C\\uD800 [getbody]",
        "oo::class create C\\uD800 {*}$body",
        "oo::class create C\\uD800 {method m {} {}",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        assert!(
            analysis.original_counted_class_metadata.is_empty(),
            "{source}"
        );
    }
}

#[test]
fn counted_empty_class_metadata_preserves_distinct_original_names() {
    crate::install_surfaces();
    let source = "oo::class create C\\uD800 {}\noo::class create C\\uD801 {}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let records = &analysis.original_counted_class_metadata;
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].name_input().bytes(), b"C\xed\xa0\x80");
    assert_eq!(records[1].name_input().bytes(), b"C\xed\xa0\x81");
    assert_ne!(records[0].name().slot(), records[1].name().slot());
    for record in records {
        assert_eq!(
            record.name_input().source_image().bytes(),
            source.as_bytes()
        );
        assert_eq!(
            record
                .metadata()
                .body()
                .original_container()
                .try_text()
                .unwrap(),
            "{}"
        );
    }
    assert!(analysis.original_class_declarations().next().is_none());
    assert!(analysis.all_classes.is_empty());
    assert!(analysis.global_scope.classes.is_empty());
}

#[test]
fn counted_class_metadata_declines_unowned_or_computed_bodies() {
    crate::install_surfaces();
    for source in [
        "oo::class create C\\uD800",
        "oo::class create C\\uD800 $body",
        "proc oo::class args {}; oo::class create C\\uD800 {}",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        assert!(
            analysis.original_counted_class_metadata.is_empty(),
            "{source}"
        );
    }
    let analysis = Analyser::new().analyse("oo::class create C {}", "tcl8.6");
    assert_eq!(
        analysis.original_counted_class_metadata,
        [] as [tcl_compiler::signature_scan::original_name::SourceDeclarationMetadata<
            tcl_compiler::analyser::types::OriginalCountedClass,
        >; 0]
    );
    assert_eq!(analysis.original_class_declarations().count(), 1);
}

#[test]
fn original_class_definers_preserve_moves_captured_prefixes_and_declaration_sites() {
    crate::install_surfaces();
    // naming.source.original-class-constructor-call
    // docs/design/analysis/name-resolution-proofs/source-original-class-constructor-call.md
    for source in [
        "rename oo::class Maker; Maker create C {method value {} {return ok}}",
        "interp alias {} Maker {} oo::class create; Maker C {method value {} {return ok}}",
        "interp alias {} Maker {} oo::class create C; Maker {method value {} {return ok}}",
        "interp alias {} Maker {} oo::class create C {method value {} {return ok}}; Maker",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let offset = u32::try_from(source.rfind("Maker").unwrap()).unwrap();
        let receipt =
            tcl_compiler::registry_invocation::source_structure::source_class_declaration_at(
                source, &analysis, offset,
            )
            .unwrap();
        let canonical = receipt.source_class(&analysis).unwrap();
        assert_eq!(canonical.metadata().qualified_name, "::C", "{source}");
        assert!(
            canonical.metadata().methods.contains_key("value"),
            "{source}"
        );
        assert_eq!(canonical.declaration_site(), receipt.factory().site());
        assert_eq!(
            canonical.name_input().original_word(),
            receipt.name_input().original_word().unwrap()
        );
        assert!(receipt.factory().obligations().contains(
                &tcl_compiler::command_binding::SourceCommandTransitionObligation::RegisteredFactoryApplicability));
    }
}

#[test]
fn original_class_member_metadata_refuses_known_source_command_barriers() {
    crate::install_surfaces();
    // naming.source.original-class-reference
    // docs/design/analysis/name-resolution-proofs/source-original-class-reference.md
    for source in [
        "class C {}; rename C {}; proc {C absent} {} {}",
        "class C {}; proc C args {}; C method absent {} {}",
    ] {
        let analysis = Analyser::new().analyse(source, "jim");
        let canonical = analysis.original_class_declarations().next().unwrap();
        assert!(
            !canonical.metadata().methods.contains_key("absent"),
            "{source}"
        );
        assert!(
            !canonical
                .metadata()
                .original_members
                .declarations()
                .any(|method| method.original_name_input().bytes() == b"absent"),
            "{source}"
        );
    }
}

#[test]
fn original_oo_configuration_updates_the_canonical_member_ledger() {
    crate::install_surfaces();
    // naming.source.original-class-constructor-call
    // docs/design/analysis/name-resolution-proofs/source-original-class-constructor-call.md
    use tcl_compiler::analyser::types::MemberSide;
    let source =
        "oo::class create C {}; oo::define C method first {} {}; oo::define C method second {} {}";
    let mut analysis = Analyser::new().analyse(source, "tcl8.6");
    let declaration =
        tcl_compiler::registry_invocation::source_structure::source_class_declaration_at(
            source, &analysis, 0,
        )
        .unwrap();
    analysis.all_classes.clear();
    let canonical = declaration.source_class(&analysis).unwrap();
    let methods = canonical
        .metadata()
        .original_members
        .methods(MemberSide::Instance)
        .unwrap();
    for name in ["first", "second"] {
        assert!(
            methods
                .iter()
                .any(|method| method.original_name_input().bytes() == name.as_bytes()),
            "{name}"
        );
    }
}
