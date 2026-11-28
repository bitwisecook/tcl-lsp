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

//! Moved from `tcl-compiler/src/analyser/types/original_linked_member.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::ResolvedAnalysisInput;
use tcl_compiler::analyser::types::AnalysisResult;
use tcl_compiler::analyser::types::ClassDef;
use tcl_compiler::analyser::types::MemberSide;
use tcl_compiler::analyser::types::OriginalSourceMethodMetadata;
use tcl_compiler::analyser::types::Scope;

use tcl_compiler::analyser::types::*;
use tcl_compiler::registry_invocation::source_structure::OriginalRegistryWords;
use tcl_compiler::registry_invocation::source_structure::source_registry_words_at;

use tcl_compiler::signature_scan::original_name::SourceDeclarationMetadata;
use tcl_compiler::signature_scan::scope::SignatureSourceNameInput;
use tcl_lexer::NativeWord;
use tcl_lexer::SourceImage;
use tcl_lexer::Span;
use tcl_syntax::naming::native_oo_link_alias_geometry;
use tcl_syntax::naming::native_oo_link_call_geometry;
use tcl_syntax::word_rules::WordValueRules;

use tcl_compiler::analyser::Analyser;

#[test]
fn linked_method_navigation_retains_source_schema_and_literal_target_data() {
    crate::install_surfaces();
    let source = "oo::class create C {method :target {} {}; constructor {} {link {:shortcut :target}}; method use {} {shortcut; :shortcut; return shortcut}}";
    for dialect in ["tcl9.0", "tcl9.1"] {
        let mut analysis = Analyser::new().analyse(source, dialect);
        analysis.all_classes.clear();
        let cursor = u32::try_from(source.find("{shortcut;").unwrap() + 1).unwrap();
        let selected = original_source_linked_member_at(&analysis, source, cursor).expect(dialect);
        assert_eq!(selected.target().original_name_input().bytes(), b":target");
        assert_eq!(selected.alias_input().bytes(), b":shortcut");
        assert!(!selected.has_coupled_name());
        assert!(selected.editable_target_span(source).is_some());
        assert!(original_source_linked_member_at(&analysis, source, cursor + 10).is_none());
        let operand = u32::try_from(source.rfind("shortcut").unwrap()).unwrap();
        assert!(original_source_linked_member_at(&analysis, source, operand).is_none());
        assert!(
            original_source_linked_member_at(
                &analysis,
                &source.replace("shortcut", "changed"),
                cursor
            )
            .is_none()
        );
    }
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let cursor = u32::try_from(source.find("{shortcut;").unwrap() + 1).unwrap();
    assert!(original_source_linked_member_at(&analysis, source, cursor).is_none());
}

#[test]
fn link_list_fields_keep_alias_target_and_edit_topology_separate() {
    crate::install_surfaces();
    let source = "oo::class create C {method foo {} {}; constructor {} {link foo {bar foo}}; method use {} {return [foo]; bar}}";
    let analysis = Analyser::new().analyse(source, "tcl9.0");
    let call = u32::try_from(source.rfind("[foo]").unwrap() + 1).unwrap();
    let selected = original_source_linked_member_at(&analysis, source, call).unwrap();
    assert!(selected.has_coupled_name());
    let class = selected.class_declaration().metadata();
    let spans = original_source_linked_member_reference_spans(
        &analysis,
        source,
        class,
        selected.target().metadata(),
        MemberSide::Instance,
    )
    .unwrap();
    let values: Vec<_> = spans.iter().map(|span| &source[span.as_range()]).collect();
    assert_eq!(values, ["foo", "foo", "foo"]);
    let pair_call = u32::try_from(source.rfind("bar").unwrap()).unwrap();
    assert!(
        !original_source_linked_member_at(&analysis, source, pair_call)
            .unwrap()
            .has_coupled_name()
    );
    let unknown = source.replace("{bar foo}", "$descriptor");
    let analysis = Analyser::new().analyse(&unknown, "tcl9.0");
    let call = u32::try_from(unknown.rfind("[foo]").unwrap() + 1).unwrap();
    assert!(original_source_linked_member_at(&analysis, &unknown, call).is_none());
}
#[test]
fn stock_classmethod_link_keeps_the_original_delegate_and_member_axis() {
    crate::install_surfaces();
    for (dialect, output) in [
        (
            "tcl9.0",
            include_str!(
                "../../../../../experiments/name-handling/tcloo-linked-source/class-delegate/9.0.4/stdout.bin"
            ),
        ),
        (
            "tcl9.1",
            include_str!(
                "../../../../../experiments/name-handling/tcloo-linked-source/class-delegate/9.1.0/stdout.bin"
            ),
        ),
    ] {
        assert!(output.contains("DELEGATE 0 FACTORY"));
        let source = "oo::class create C {constructor {} {link factory}; classmethod factory {} {}; method use {} {factory}}";
        let analysis = Analyser::new().analyse(source, dialect);
        let cursor = u32::try_from(source.rfind("factory").unwrap()).unwrap();
        let linked = original_source_linked_member_at(&analysis, source, cursor).unwrap();
        assert_eq!(linked.target().side(), MemberSide::ClassObject);
        assert!(linked.target().native_class_delegate());
        let references = original_source_linked_member_reference_spans(
            &analysis,
            source,
            linked.class_declaration().metadata(),
            linked.target().metadata(),
            MemberSide::ClassObject,
        )
        .unwrap();
        assert_eq!(references.len(), 2);
    }
}

#[cfg(any())] // P04-TODO
#[test]
fn original_link_advice_refuses_malformed_foreign_and_conflicting_receipts() {
    crate::install_surfaces();
    fn change_report_labels(scope: &mut Scope) {
        scope.name = "::report-only".to_owned();
        for child in &mut scope.children {
            change_report_labels(child);
        }
    }

    for descriptor in ["{}", "{route first second}", "$descriptor"] {
        let source = format!(
            "oo::class create C {{method first {{}} {{}}; method second {{}} {{}}; constructor {{}} {{link {descriptor}}}; method use {{}} {{route}}}}"
        );
        let analysis = Analyser::new().analyse(&source, "tcl9.0");
        let cursor = u32::try_from(source.rfind("route").unwrap()).unwrap();
        assert!(
            original_source_linked_member_at(&analysis, &source, cursor).is_none(),
            "{descriptor}"
        );
    }
    let conflicting = "oo::class create C {method first {} {}; method second {} {}; constructor {} {link {route first} {route second}}; method use {} {route}}";
    let analysis = Analyser::new().analyse(conflicting, "tcl9.0");
    let cursor = u32::try_from(conflicting.rfind("route").unwrap()).unwrap();
    assert!(original_source_linked_member_at(&analysis, conflicting, cursor).is_none());

    let source =
        "oo::class create C {method foo {} {}; constructor {} {link foo}; method use {} {foo}}";
    let mut analysis = Analyser::new().analyse(source, "tcl9.0");
    let cursor = u32::try_from(source.rfind("foo").unwrap()).unwrap();
    let genuine = original_source_linked_member_at(&analysis, source, cursor).unwrap();

    change_report_labels(&mut analysis.global_scope);
    for class in analysis.all_classes.values_mut() {
        class.qualified_name = "::report-only".to_owned();
        class.linked_members.clear();
    }
    assert_eq!(
        original_source_linked_member_at(&analysis, source, cursor)
            .unwrap()
            .target(),
        genuine.target()
    );
    let foreign_source = format!("{source}\n# independent source image\n");
    let foreign = Analyser::new().analyse(&foreign_source, "tcl9.0");
    let foreign_link = original_source_linked_member_at(&foreign, &foreign_source, cursor).unwrap();
    let mut foreign_ancestry = genuine.clone();
    foreign_ancestry.target_input = foreign_link.target_input().clone();
    assert!(foreign_ancestry.editable_target_span(source).is_none());
    let class = genuine.class_declaration();
    assert!(original_source_linked_members_for_class(&foreign, &foreign_source, class).is_none());
    analysis.resolved_input = Analyser::new().analyse(source, "tcl9.1").resolved_input;
    assert!(original_source_linked_member_at(&analysis, source, cursor).is_none());
}

#[test]
fn link_does_not_borrow_a_changed_or_unrelated_classmethod_delegate() {
    crate::install_surfaces();
    let source = "oo::class create C {constructor {} {link factory}; classmethod factory {} {}; method factory {} {}; method use {} {factory}}";
    let analysis = Analyser::new().analyse(source, "tcl9.0");
    let cursor = u32::try_from(source.rfind("factory").unwrap()).unwrap();
    let linked = original_source_linked_member_at(&analysis, source, cursor).unwrap();
    assert_eq!(linked.target().side(), MemberSide::Instance);
    assert!(!linked.target().native_class_delegate());
    let changed = "oo::class create C {constructor {} {link factory}; classmethod factory {} {}; method use {} {factory}}; oo::define C {self method factory {} {return OTHER}}";
    let analysis = Analyser::new().analyse(changed, "tcl9.0");
    let class = analysis.original_class_declarations().next().unwrap();
    let instance = class
        .metadata()
        .original_members
        .methods(MemberSide::Instance)
        .unwrap();
    assert!(
        instance
            .iter()
            .any(|method| method.original_name_input().bytes() == b"factory"
                && method.native_class_delegate())
    );
    let class_object = class
        .metadata()
        .original_members
        .methods(MemberSide::ClassObject)
        .unwrap();
    assert!(
        class_object
            .iter()
            .any(|method| method.original_name_input().bytes() == b"factory"
                && !method.native_class_delegate())
    );
    let cursor = u32::try_from(changed.find("{factory}").unwrap() + 1).unwrap();
    assert!(original_source_linked_member_at(&analysis, changed, cursor).is_none());
}
