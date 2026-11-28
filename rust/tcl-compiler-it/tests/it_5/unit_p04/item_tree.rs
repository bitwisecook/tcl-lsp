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

//! Moved from `tcl-compiler/src/analyser/item_tree.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::BTreeSet;
use std::collections::HashSet;
use tcl_compiler::analyser::item_tree::*;
use tcl_compiler::analyser::types::AnalysisResult;
use tcl_compiler::analyser::types::Scope;
use tcl_compiler::analyser::types::ScopeKind;
use tcl_compiler::signature_scan::formal_count::SourceFormalCount;
use tcl_compiler::signature_scan::formal_count::SourceFormalCountProjection;
use tcl_compiler::signature_scan::types::ParamDef;
use tcl_lexer::Span;

use tcl_compiler::analyser::Analyser;

fn build(src: &str) -> (ItemTree, FileDecls) {
    let mut a = Analyser::new();
    let result = a.analyse(src, "tcl8.6");
    let tree = ItemTree::from_analysis(&result, &a.ensemble_namespaces);
    let decls = tree.file_decls();
    (tree, decls)
}

#[test]
fn top_level_and_nested_procs_are_items() {
    crate::install_surfaces();
    let (_, decls) = build("proc foo {a b} { set x 1 }\nnamespace eval ns { proc bar {} {} }");
    assert!(decls.procs.contains("::foo"));
    assert!(decls.procs.contains("::ns::bar"));
    assert!(decls.namespaces.contains("::ns"));
}

#[test]
fn body_nested_proc_is_an_item() {
    crate::install_surfaces();
    // The analyser records procs defined inside proc bodies; the item tree
    // must too: a body edit adding or removing a nested definition is a
    // signature change.
    let (_, decls) = build("proc outer {} { proc ::inner {} {} }");
    assert!(decls.procs.contains("::outer"));
    assert!(decls.procs.contains("::inner"));
}

#[test]
fn classes_methods_and_ensembles() {
    crate::install_surfaces();
    let src = "oo::class create Shape {\n  method area {} { return 0 }\n  constructor {} {}\n}\nnamespace eval ::e { namespace ensemble create }";
    let (tree, decls) = build(src);
    assert!(decls.classes.contains("::Shape"));
    assert!(decls.ensembles.contains("::e"));
    assert!(
        tree.items
            .iter()
            .any(|it| it.sig.id.kind == ItemKind::Method && it.sig.id.key.contains("area"))
    );
}

#[test]
fn item_tree_is_deterministic() {
    crate::install_surfaces();
    let src = "proc a {} {}\nproc b {} {}\nproc c {} {}\nnamespace eval n { proc d {} {} }";
    let (t1, _) = build(src);
    let (t2, _) = build(src);
    assert_eq!(t1, t2, "item tree must be order-stable across runs");
}

#[test]
fn original_item_headers_survive_display_collision_and_cleared_ui_maps() {
    crate::install_surfaces();
    let mut analyser = Analyser::new();
    let mut result = analyser.analyse(
            r"proc p\uD800 {} {}; proc p\uD801 {} {}; oo::class create C\uD800 {}; oo::class create C\uD801 {}",
            "tcl8.6",
        );
    assert_eq!(result.original_procedure_declarations().count(), 2);
    assert_eq!(result.original_class_declarations().count(), 2);
    result.all_procs.clear();
    result.all_classes.clear();
    let tree = ItemTree::from_analysis(&result, &analyser.ensemble_namespaces);
    let decls = FileDecls::from_sigs(tree.sigs().iter());
    assert_eq!(decls.original_declarations.len(), 4);
    let names = decls
        .original_declarations
        .iter()
        .map(|header| {
            (
                header.kind(),
                header.name().slot().simple.as_bytes().to_vec(),
            )
        })
        .collect::<HashSet<_>>();
    assert!(names.contains(&(ItemKind::Proc, b"p\xed\xa0\x80".to_vec())));
    assert!(names.contains(&(ItemKind::Proc, b"p\xed\xa0\x81".to_vec())));
    assert!(names.contains(&(ItemKind::Class, b"C\xed\xa0\x80".to_vec())));
    assert!(names.contains(&(ItemKind::Class, b"C\xed\xa0\x81".to_vec())));
}

#[test]
fn original_item_header_excludes_body_source_and_length() {
    crate::install_surfaces();
    let (before, before_decls) = build("proc p {a} { return 1 }");
    let (after, after_decls) = build("proc p {a} { return LONGER }");
    assert_eq!(before.sigs(), after.sigs());
    assert_eq!(before_decls, after_decls);
    assert_eq!(before_decls.original_declarations.len(), 1);
    assert_ne!(before.items[0].body_span, after.items[0].body_span);
}

#[test]
fn file_decls_match_analysis_decl_sets() {
    crate::install_surfaces();
    // The contract the corpus gate enforces at scale: file_decls equals the
    // analyser's own decl maps. True by construction while the tree is built
    // from `AnalysisResult`; the guard bites if an independent extractor is
    // swapped in.
    let src = "proc p {} {}\noo::class create K {}\nnamespace eval z { namespace ensemble create\n proc q {} {} }";
    let mut a = Analyser::new();
    let result = a.analyse(src, "tcl8.6");
    let decls = ItemTree::from_analysis(&result, &a.ensemble_namespaces).file_decls();
    let want_procs: BTreeSet<String> = result.all_procs.keys().cloned().collect();
    let want_classes: BTreeSet<String> = result.all_classes.keys().cloned().collect();
    let want_aliases: BTreeSet<String> = result.command_aliases.keys().cloned().collect();
    let want_ensembles: BTreeSet<String> = a.ensemble_namespaces.iter().cloned().collect();
    assert_eq!(decls.procs, want_procs);
    assert_eq!(decls.classes, want_classes);
    assert_eq!(decls.aliases, want_aliases);
    assert_eq!(decls.ensembles, want_ensembles);
}

#[test]
fn formal_count_headers_retain_c_and_jim_grammar_without_body_bytes() {
    crate::install_surfaces();
    // naming.database.original-formal-count-header
    // docs/design/analysis/name-resolution-proofs/database-original-formal-count-header.md
    use tcl_compiler::signature_scan::formal_count::SourceFormalCountOrigin;
    for (dialect, minimum, grammar) in [
        ("tcl8.4", 3, tcl_dialect::ParameterGrammar::Tcl),
        ("tcl8.5", 3, tcl_dialect::ParameterGrammar::Tcl),
        ("tcl8.6", 3, tcl_dialect::ParameterGrammar::Tcl),
        ("tcl9.0", 3, tcl_dialect::ParameterGrammar::Tcl),
        ("tcl9.1", 3, tcl_dialect::ParameterGrammar::Tcl),
        ("jim", 2, tcl_dialect::ParameterGrammar::Jim),
    ] {
        let analyse = |source: &str| {
            let mut analyser = Analyser::new();
            let result = analyser.analyse(source, dialect);
            ItemTree::from_analysis(&result, &analyser.ensemble_namespaces)
        };
        let before = analyse("proc mixed {a {b B} c} {return FIRST}");
        let after = analyse("proc mixed {a {b B} c} {return A_LONGER_BODY}");
        let count = before.items[0].sig.formal_count;
        assert_eq!(
            count.arity(),
            tcl_registry::Arity::new(minimum, 3),
            "{dialect}"
        );
        assert_eq!(
            count.origin(),
            SourceFormalCountOrigin::OriginalSource,
            "{dialect}"
        );
        assert_eq!(count.parameter_grammar(), Some(grammar), "{dialect}");
        assert_eq!(before.sigs(), after.sigs(), "{dialect}");
        assert_eq!(before.file_decls(), after.file_decls(), "{dialect}");
        assert_eq!(
            before.items[0]
                .sig
                .original_declaration
                .as_ref()
                .unwrap()
                .formal_count_projection(),
            count
        );
    }
}

#[test]
fn logical_header_counts_keep_original_formals_without_selecting_an_engine() {
    crate::install_surfaces();
    use tcl_compiler::signature_scan::formal_count::SourceFormalCountOrigin;
    let analyse = |source: &str| {
        let mut analyser = Analyser::new();
        let result = analyser.analyse(source, "tcl");
        let input = result.resolved_input.as_ref().unwrap();
        assert!(input.has_logical_source_name_context());
        for declaration in result.original_procedure_declarations() {
            assert!(
                result
                    .original_procedure_formals(
                        declaration,
                        input.borrowed_context_registry().commands(),
                    )
                    .is_none()
            );
        }
        ItemTree::from_analysis(&result, &analyser.ensemble_namespaces)
    };
    for (formals, expected) in [
        ("", tcl_registry::Arity::new(0, 0)),
        ("left right", tcl_registry::Arity::new(2, 2)),
        ("left {right DEFAULT}", tcl_registry::Arity::new(1, 2)),
        (
            "left args",
            tcl_registry::Arity::new(1, tcl_registry::Arity::UNLIMITED),
        ),
    ] {
        let before = analyse(&format!("proc subject {{{formals}}} {{}}"));
        let after = analyse(&format!(
            "proc subject {{{formals}}} {{return A_LONGER_BODY}}"
        ));
        let signature = &before.items[0].sig;
        assert!(signature.logical_source_coordinate.is_some());
        let header = signature.original_declaration.as_ref().unwrap();
        assert_eq!(
            header.formal_count_projection().origin(),
            SourceFormalCountOrigin::Unknown,
        );
        assert_eq!(header.formal_count_projection().parameter_grammar(), None);
        assert_eq!(signature.formal_count.arity(), expected);
        assert_eq!(
            signature.formal_count.origin(),
            SourceFormalCountOrigin::LogicalSource
        );
        assert_eq!(signature.formal_count.parameter_grammar(), None);
        assert_eq!(before.sigs(), after.sigs());
    }
    for (formals, requires_card) in [
        ("{optional DEFAULT} required", true),
        ("first args last", true),
        (r"{arg\s}", false),
        ("arg\0suffix", false),
        (r"{arg \u0000}", false),
    ] {
        let tree = analyse(&format!("proc subject {{{formals}}} {{}}"));
        let signature = &tree.items[0].sig;
        if requires_card {
            assert!(signature.logical_source_coordinate.is_some());
        }
        assert_eq!(
            signature.formal_count.origin(),
            SourceFormalCountOrigin::Unknown
        );
        assert_eq!(signature.formal_count.arity(), tcl_registry::Arity::any());
    }
}

#[test]
fn original_formal_count_header_ignores_reported_parameter_labels() {
    crate::install_surfaces();
    // naming.database.original-formal-count-header
    // docs/design/analysis/name-resolution-proofs/database-original-formal-count-header.md
    let mut analyser = Analyser::new();
    let mut result = analyser.analyse("proc p {a args} {}", "tcl8.6");
    let original = result.all_procs["::p"].formal_count_projection();
    let metadata = result.all_procs.get_mut("::p").unwrap();
    metadata.params.clear();
    assert_eq!(metadata.formal_count_projection(), original);
    result.all_procs.clear();
    let tree = ItemTree::from_analysis(&result, &analyser.ensemble_namespaces);
    assert_eq!(tree.items.len(), 1);
    assert_eq!(tree.items[0].sig.formal_count, original);
    assert_eq!(
        original.arity(),
        tcl_registry::Arity::new(1, tcl_registry::Arity::UNLIMITED)
    );
    let unknown = SourceFormalCount::Unknown.projection(&[], false);
    assert_eq!(
        unknown.origin(),
        tcl_compiler::signature_scan::formal_count::SourceFormalCountOrigin::Unknown
    );
    assert_eq!(unknown.arity(), tcl_registry::Arity::any());
    assert_eq!(unknown.parameter_grammar(), None);
}
