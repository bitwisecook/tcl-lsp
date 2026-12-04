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

//! Original source, command, class and workspace rename coverage.

use super::*;

// Source test: rename::conditional_source_alpha_tests::conditional_source_alpha_preserves_supplementary_unicode_source_geometry
#[test]
fn rename_000_conditional_source_alpha_preserves_supplementary_unicode_source_geometry() {
    crate::install_surfaces();
    let source = "set {café🙂} 1\nputs ${café🙂}\n";
    let analysis = analyse_logical(source);
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    assert!(rename_with_diagnosis(source, profile, 1, 7, "new", &analysis, None).is_err());
    assert!(prepare_conditional_variable_rename(source, 1, 7, &analysis).is_some());
    let proposal = conditional_variable_rename_with_diagnosis(source, 1, 7, "new", &analysis)
        .expect("source-local Unicode variable edit");
    assert_eq!(proposal.generated_source, "set {new} 1\nputs ${new}\n");
    assert_eq!(
        proposal.edits,
        vec![
            TextEdit {
                range: LspRange {
                    start_line: 0,
                    start_character: 4,
                    end_line: 0,
                    end_character: 12
                },
                new_text: "{new}".to_owned(),
            },
            TextEdit {
                range: LspRange {
                    start_line: 1,
                    start_character: 7,
                    end_line: 1,
                    end_character: 13
                },
                new_text: "new".to_owned(),
            },
        ]
    );
    assert!(
        conditional_variable_rename_with_diagnosis(
            &(source.to_owned() + " "),
            1,
            7,
            "new",
            &analysis,
        )
        .is_err()
    );
}

// Source test: rename::conditional_source_alpha_tests::conditional_source_alpha_proposes_two_edits_without_native_permission
#[test]
fn rename_001_conditional_source_alpha_proposes_two_edits_without_native_permission() {
    crate::install_surfaces();
    let source = "set {x} 1\nputs ${x}\n";
    let analysis = analyse_logical(source);
    assert!(prepare_rename(source, 1, 7, &analysis).is_none());
    assert!(prepare_conditional_variable_rename(source, 1, 7, &analysis).is_some());
    let edits = conditional_variable_rename_with_diagnosis(source, 1, 7, "new", &analysis).unwrap();
    assert_eq!(edits.edits.len(), 2);
    assert_eq!(edits.generated_source, "set {new} 1\nputs ${new}\n");
    assert!(
        conditional_variable_rename_with_diagnosis(
            &(source.to_owned() + " "),
            1,
            7,
            "new",
            &analysis
        )
        .is_err()
    );
}

// Source test: rename::conditional_source_alpha_tests::conditional_source_alpha_refuses_trace_and_string_name_uses
#[test]
fn rename_002_conditional_source_alpha_refuses_trace_and_string_name_uses() {
    crate::install_surfaces();
    for source in [
        "trace add variable x write callback\nset x 1\nputs $x\n",
        "set x 1\nputs $x\nlist x\n",
    ] {
        let analysis = analyse(source);
        let line = if source.starts_with("trace") { 2 } else { 1 };
        assert!(
            conditional_variable_rename_with_diagnosis(source, line, 6, "new", &analysis).is_err(),
            "{source}"
        );
    }
}

// Source test: rename::selected_replacement_qualification_tests::logical_rename_proposals_share_qualification_and_reject_unsafe_public_inputs
#[test]
fn rename_003_logical_rename_proposals_share_qualification_and_reject_unsafe_public_inputs() {
    crate::install_surfaces();
    let source = "proc original {} {}; original";
    let analysis = Analyser::new().analyse(source, "tcl");
    let index =
        tcl_lsp_core::workspace_index::WorkspaceIndex::from_documents([("provider", &analysis)]);
    assert!(index.allows_lexical_rename_advice());
    for replacement in ["", "::escape", "nested::escape", "has space", "$computed"] {
        assert_eq!(
            cross_document_symbol_edits("::original", replacement, &index, "caller"),
            [] as [tcl_lsp_core::rename::WorkspaceTextEdit; 0]
        );
        assert!(workspace_symbol_rename_edits("::original", replacement, &index).is_none());
    }
    assert!(workspace_symbol_rename_edits("::original", "replacement", &index).is_some());
}

// Source test: rename::source_declaration_rename_tests::logical_variable_rename_uses_original_edit_coverage_and_refuses_alias_only_anchors
#[test]
fn rename_004_logical_variable_rename_uses_original_edit_coverage_and_refuses_alias_only_anchors() {
    crate::install_surfaces();
    let source = "set actual 1; puts $actual";
    let analysis = Analyser::new().analyse(source, "tcl");
    let conditional =
        conditional_variable_rename_with_diagnosis(source, 0, 4, "changed", &analysis).unwrap();
    assert_eq!(conditional.edits.len(), 2);
    assert_eq!(conditional.generated_source, "set changed 1; puts $changed");
    let source = "proc p {i} {upvar ::n::a($i) data; puts $data}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let offset = u32::try_from(source.find(" data;").unwrap() + 1).unwrap();
    let index = LineIndex::new(source);
    let position = index.position_at_utf16(offset, source);
    assert_eq!(
        rename(
            source,
            tcl_dialect::DialectProfile::plain_tcl(),
            position.line,
            position.character.get(),
            "changed",
            &analysis,
            None,
        ),
        [] as [tcl_lsp_core::rename::TextEdit; 0]
    );
    assert!(
        conditional_variable_rename_with_diagnosis(
            source,
            position.line,
            position.character.get(),
            "changed",
            &analysis
        )
        .is_err()
    );
}

// Source test: rename::tests::commands::a_dynamic_map_leaves_the_dispatch_word_unattributed_1281
#[test]
fn rename_005_a_dynamic_map_leaves_the_dispatch_word_unattributed_1281() {
    crate::install_surfaces();
    let src = "namespace eval ::app::widget {}\n\
                   proc ::app::widget::Show {} { return \"showing\" }\n\
                   set m [list show ::app::widget::Show]\n\
                   namespace ensemble create -command ::app::widget -map $m\n\
                   puts [::app::widget show]\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        20,
        "Display",
        &analysis,
        None,
    );
    let applied = apply_edits(src, &edits);
    assert!(
        applied.contains("puts [::app::widget show]"),
        "an unattributed dispatch word must not be rewritten: {applied}"
    );
}

// Source test: rename::tests::commands::an_undispatched_map_target_refuses_rather_than_leave_the_map_stale
#[test]
fn rename_006_an_undispatched_map_target_refuses_rather_than_leave_the_map_stale() {
    crate::install_surfaces();
    let src = "proc ::app::Show {} { return \"showing\" }\n\
                   namespace ensemble create -command ::app::widget \
                   -map {show ::app::Show}\n";
    let analysis = analyse(src);
    let result = rename_with_diagnosis(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        12,
        "Display",
        &analysis,
        None,
    );
    assert!(
        result.as_ref().is_err() || result.as_ref().is_ok_and(Vec::is_empty),
        "{result:?}"
    );
}

// Source test: rename::tests::commands::cross_document_symbol_edits_apply_the_ensemble_map_gate_1281
#[test]
fn rename_007_cross_document_symbol_edits_apply_the_ensemble_map_gate_1281() {
    use tcl_lsp_core::workspace_index::WorkspaceIndex;
    crate::install_surfaces();

    let map_lib = analyse_tcl(
        "namespace eval ::app::widget {}\n\
             proc ::app::widget::Show {} { return \"showing\" }\n\
             namespace ensemble create -command ::app::widget \
             -map {show ::app::widget::Show}\n\
             puts [::app::widget show]\n",
    );
    let index = WorkspaceIndex::from_documents([("file:///lib.tcl", &map_lib)]);
    let edits = cross_document_symbol_edits(
        "::app::widget::Show",
        "Display",
        &index,
        "file:///caller.tcl",
    );
    assert!(
        edits.iter().all(|e| e.new_text != "Display"),
        "the -map key is arbitrary — no bare-tail edit may target the \
             dispatch word: {edits:?}",
    );
    assert!(
        edits.iter().any(|e| e.new_text == "::app::widget::Display"),
        "the declaration and the -map value must still be rewritten: {edits:?}",
    );

    let sub_lib = analyse_tcl(
        "namespace eval ::app::widget {\n    \
             proc alpha {} { return \"alpha!\" }\n    \
             namespace ensemble create -command ::app::widget -subcommands {alpha}\n\
             }\n\
             puts [::app::widget alpha]\n",
    );
    let index = WorkspaceIndex::from_documents([("file:///lib.tcl", &sub_lib)]);
    let edits =
        cross_document_symbol_edits("::app::widget::alpha", "beta", &index, "file:///caller.tcl");
    assert!(
        edits.iter().filter(|e| e.new_text == "beta").count() >= 2,
        "a -subcommands entry and its dispatch word must both follow the \
             target through the same path: {edits:?}",
    );
}

// Source test: rename::tests::commands::cross_document_symbol_edits_leaves_wildcard_imported_call_site_untouched
#[test]
fn rename_008_cross_document_symbol_edits_leaves_wildcard_imported_call_site_untouched() {
    use tcl_lsp_core::workspace_index::WorkspaceIndex;
    crate::install_surfaces();
    // The wildcard import resolves `app.tcl`'s bare `helper` to the export:
    // tclsh 8.6.18 and 9.0.4 fail with `invalid command name` after a
    // declaration-only rename, so no partial edit set is offered.
    let mymod = analyse("namespace eval ::mymod { proc helper {} {}\n namespace export helper }\n");
    let app = analyse(
        "namespace eval ::app {\n    namespace import ::mymod::*\n    proc run {} { helper }\n}\n",
    );
    let index =
        WorkspaceIndex::from_documents([("file:///mymod.tcl", &mymod), ("file:///app.tcl", &app)]);
    // `current_uri` is a third, unrelated file so `mymod.tcl`'s own
    // declaration is not excluded from this cross-document sweep.
    let edits =
        cross_document_symbol_edits("::mymod::helper", "helper2", &index, "file:///caller.tcl");
    assert_eq!(edits, [] as [WorkspaceTextEdit; 0]);
}

// Source test: rename::tests::commands::cross_document_symbol_edits_rewrite_import_pattern_and_rename_old_word
#[test]
fn rename_009_cross_document_symbol_edits_rewrite_import_pattern_and_rename_old_word() {
    use tcl_lsp_core::workspace_index::WorkspaceIndex;
    crate::install_surfaces();
    // `::mymod::helper` is imported by `::app` and renamed-away in a third
    // file; renaming the source must rewrite the `namespace import` pattern
    // and the `rename` OLD word so both stay bound to the new name — but
    // never the local imported/renamed *usages*.
    let mymod =
        analyse_tcl("namespace eval ::mymod { proc helper {} {}\n namespace export helper }\n");
    let app = analyse_tcl("namespace eval ::app {\n    namespace import ::mymod::helper\n}\n");
    let ren = analyse_tcl("rename ::mymod::helper legacy\n");
    let index = WorkspaceIndex::from_documents([
        ("file:///mymod.tcl", &mymod),
        ("file:///app.tcl", &app),
        ("file:///ren.tcl", &ren),
    ]);
    let edits =
        cross_document_symbol_edits("::mymod::helper", "helper2", &index, "file:///mymod.tcl");
    // The import pattern (app.tcl) and the rename OLD word (ren.tcl) both
    // become the new fully-qualified name.
    assert_eq!(edits.len(), 2, "{edits:?}");
    let app_edit = edits
        .iter()
        .find(|e| e.uri == "file:///app.tcl")
        .expect("import pattern edit");
    assert_eq!(app_edit.new_text, "::mymod::helper2");
    let ren_edit = edits
        .iter()
        .find(|e| e.uri == "file:///ren.tcl")
        .expect("rename OLD edit");
    assert_eq!(ren_edit.new_text, "::mymod::helper2");
}

// Source test: rename::tests::commands::find_references_still_reports_both_ensemble_dispatch_sites_1281
#[test]
fn rename_010_find_references_still_reports_both_ensemble_dispatch_sites_1281() {
    crate::install_surfaces();
    let map_src = "namespace eval ::app::widget {}\n\
                       proc ::app::widget::Show {} { return \"showing\" }\n\
                       namespace ensemble create -command ::app::widget \
                       -map {show ::app::widget::Show}\n\
                       puts [::app::widget show]\n";
    let analysis = analyse(map_src);
    let refs = tcl_lsp_core::references::references(
        map_src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        20,
        &analysis,
        false,
    );
    assert!(
        refs.iter().any(|r| r.start_line == 3),
        "the -map dispatch site is a reference: {refs:?}"
    );

    let sub_src = "namespace eval ::app::widget {\n    \
                       proc alpha {} { return \"alpha!\" }\n    \
                       namespace ensemble create -command ::app::widget \
                       -subcommands {alpha}\n\
                       }\n\
                       puts [::app::widget alpha]\n";
    let analysis = analyse(sub_src);
    let refs = tcl_lsp_core::references::references(
        sub_src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        9,
        &analysis,
        false,
    );
    assert!(
        refs.iter().any(|r| r.start_line == 4),
        "the -subcommands dispatch site is a reference: {refs:?}"
    );
}

// Source test: rename::tests::commands::original_primary_command_rename_uses_canonical_opaque_inputs_and_atomic_prepare
#[test]
fn rename_011_original_primary_command_rename_uses_canonical_opaque_inputs_and_atomic_prepare() {
    crate::install_surfaces();
    // Implementation contract: naming.editor.original-command-rename-plans
    // docs/design/analysis/name-resolution-proofs/original-command-rename-plans.md
    let source = "proc p\\uD800 {argument} {return $argument}\np\\uD800 value\n";
    let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
    let prepared = prepare_rename(source, 0, 7, &analysis).unwrap();
    assert_eq!(prepared.placeholder, "p\\uD800");
    let profile = tcl_lsp_core::profile_for_dialect("tcl8.6");
    let edits = rename_with_diagnosis(source, profile, 0, 7, "changed", &analysis, None).unwrap();
    assert_eq!(edits.len(), 2);
    let mut changed = source.to_owned();
    for edit in edits.iter().rev() {
        let start = lsp_offset(source, edit.range.start_line, edit.range.start_character);
        let end = lsp_offset(source, edit.range.end_line, edit.range.end_character);
        changed.replace_range(start as usize..end as usize, &edit.new_text);
    }
    assert_eq!(
        changed,
        "proc changed {argument} {return $argument}\nchanged value\n"
    );
    assert!(prepare_rename("# displaced\n", 0, 5, &analysis).is_none());
    assert!(
        rename_with_diagnosis("# displaced\n", profile, 0, 5, "changed", &analysis, None).is_err()
    );
}

// Source test: rename::tests::commands::prepare_rename_returns_range_for_class
#[test]
fn rename_012_prepare_rename_returns_range_for_class() {
    crate::install_surfaces();
    let src = "oo::class create MyClass {}\n";
    let analysis = analyse(src);
    let p = prepare_rename(src, 0, 17, &analysis).expect("expected prepare_rename on class");
    assert_eq!(p.placeholder, "MyClass");
    // Anchored at the class name span.
    assert_eq!(p.range.start_line, 0);
    // The span sits at column 17.
    assert_eq!(p.range.start_character, 17);
}

// Source test: rename::tests::commands::rename_class_at_call_site_also_works
#[test]
fn rename_013_rename_class_at_call_site_also_works() {
    crate::install_surfaces();
    // Cursor on the `MyClass` head of an invocation — same
    // outcome as renaming from the declaration.
    let src = "oo::class create MyClass {\n}\nMyClass new\n";
    let analysis = analyse(src);
    // Cursor on the `MyClass` in `MyClass new` (line 2, col 3).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        2,
        3,
        "Renamed",
        &analysis,
        None,
    );
    assert!(!edits.is_empty(), "{edits:?}");
    let texts: Vec<&str> = edits.iter().map(|e| e.new_text.as_str()).collect();
    assert!(
        texts.iter().all(|t| *t == "Renamed"),
        "expected every edit to be `Renamed`; got {texts:?}",
    );
}

// Source test: rename::tests::commands::rename_class_at_decl_rewrites_decl_and_calls
#[test]
fn rename_014_rename_class_at_decl_rewrites_decl_and_calls() {
    crate::install_surfaces();
    // `oo::class create MyClass { ... }` plus a `MyClass new`
    // invocation — both should be rewritten.
    let src = "oo::class create MyClass {\n\
                       method greet {} {}\n\
                   }\n\
                   MyClass new\n";
    let analysis = analyse(src);
    // Cursor on the `MyClass` declaration name (column 17).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        0,
        17,
        "Renamed",
        &analysis,
        None,
    );
    let texts: Vec<&str> = edits.iter().map(|e| e.new_text.as_str()).collect();
    assert!(!edits.is_empty(), "expected non-empty edits");
    assert!(
        texts.iter().all(|t| *t == "Renamed"),
        "every replacement should be `Renamed`; got {texts:?}",
    );
    // The decl site + the `MyClass new` call site = 2 edits
    // (more if the analyser surfaces inheritance refs).
    assert!(edits.len() >= 2, "{edits:?}");
}

// Source test: rename::tests::commands::rename_class_blocked_when_shadowing_builtin
#[test]
fn rename_015_rename_class_blocked_when_shadowing_builtin() {
    crate::install_surfaces();
    let src = "oo::class create MyClass {}\nMyClass new\n";
    let analysis = analyse(src);
    let mut r = tcl_registry::CommandRegistry::build_default();
    r.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        17,
        "if",
        &analysis,
        Some(&r),
    );
    assert!(
        edits.is_empty(),
        "renaming to a built-in should be blocked; got {edits:?}",
    );
}

// Source test: rename::tests::commands::rename_class_refuses_dynamic_relation_reflected_and_colliding_uses
#[test]
fn rename_016_rename_class_refuses_dynamic_relation_reflected_and_colliding_uses() {
    crate::install_surfaces();
    for source in [
        "oo::class create MyClass {}\nset c MyClass\n$c new\n",
        "oo::class create MyClass {}\nset c MyClass\noo::define $c {method m {} {}}\n",
        "oo::class create MyClass {}\nMyClass create obj\n\
             if {[info object class obj] eq \"::MyClass\"} {puts same}\n",
        "oo::class create MyClass {}\noo::class create Sub {superclass MyClass}\n",
        "oo::class create MyClass {}\noo::class create Other {mixin MyClass}\n",
        "oo::class create MyClass {}\nset b MyClass\noo::class create Sub {superclass $b}\n",
        "oo::class create MyClass {\n    forward mk MyClass new\n}\n",
        "oo::class create MyClass {}\nproc Renamed {} {}\nMyClass new\n",
        "oo::class create MyClass {}\noo::class create Renamed {}\n",
        "oo::class create MyClass {superclass ::pkg::Base}\nMyClass new\n",
        "oo::class create MyClass {\n    method isme {} {string equal [self class] ::MyClass}\n}\n",
        "oo::class create MyClass {\n    \
             method isme {} {string equal [info object class [self]] ::MyClass}\n}\n",
    ] {
        let analysis = analyse(source);
        let result = rename_with_diagnosis(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            0,
            17,
            "Renamed",
            &analysis,
            None,
        );
        assert!(
            !matches!(&result, Ok(edits) if !edits.is_empty()),
            "{source}: {result:?}"
        );
    }
}

// Source test: rename::tests::commands::rename_class_rejects_unsafe_new_name
#[test]
fn rename_017_rename_class_rejects_unsafe_new_name() {
    crate::install_surfaces();
    let src = "oo::class create MyClass {}\nMyClass new\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        17,
        "1bad",
        &analysis,
        None,
    );
    assert!(edits.is_empty(), "{edits:?}");
}

// Source test: rename::tests::commands::rename_class_whose_method_body_calls_a_procedure
#[test]
fn rename_018_rename_class_whose_method_body_calls_a_procedure() {
    crate::install_surfaces();
    let source = "proc helper {} {return h}\n\
                      oo::class create MyClass {\n    method greet {} {set greeting \"hi [helper]\"}\n}\n\
                      MyClass new\n";
    let edits = rename_at_8_6(source, 1, 17, "Renamed").unwrap();
    assert_eq!(
        apply_edits(source, &edits),
        "proc helper {} {return h}\n\
             oo::class create Renamed {\n    method greet {} {set greeting \"hi [helper]\"}\n}\n\
             Renamed new\n"
    );
}

// Source test: rename::tests::commands::rename_class_with_a_superclass_rewrites_every_static_call_head
#[test]
fn rename_019_rename_class_with_a_superclass_rewrites_every_static_call_head() {
    crate::install_surfaces();
    let source = "oo::class create Base {}\n\
                      oo::class create MyClass {\n    superclass Base\n    method m {} {}\n}\n\
                      MyClass new\n\
                      namespace eval ns { MyClass new }\n";
    let analysis = analyse(source);
    let edits = rename_with_diagnosis(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        1,
        17,
        "Renamed",
        &analysis,
        None,
    )
    .unwrap();
    assert_eq!(
        apply_edits(source, &edits),
        "oo::class create Base {}\n\
             oo::class create Renamed {\n    superclass Base\n    method m {} {}\n}\n\
             Renamed new\n\
             namespace eval ns { Renamed new }\n"
    );
}

// Source test: rename::tests::commands::rename_leaves_wildcard_imported_bareword_call_site_untouched_same_document
#[test]
fn rename_020_rename_leaves_wildcard_imported_bareword_call_site_untouched_same_document() {
    crate::install_surfaces();
    // tclsh 8.6.18 and 9.0.4: the wildcard import resolves the bare `bar` to
    // the export, so a declaration-only rename gives `invalid command name
    // "bar"`; declaration, export and call together still return 1. No
    // partial edit set is offered.
    let src = "namespace eval Foo {\n    proc bar {} { return 1 }\n    namespace export bar\n}\nnamespace import ::Foo::*\nbar\n";
    let analysis = analyse(src);
    // Cursor on the `bar` declaration (line 1, col 9).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        9,
        "baz",
        &analysis,
        None,
    );
    assert_eq!(edits, [] as [TextEdit; 0]);
}

// Source test: rename::tests::commands::rename_namespaced_proc_keeps_namespace_prefix_at_decl
#[test]
fn rename_021_rename_namespaced_proc_keeps_namespace_prefix_at_decl() {
    crate::install_surfaces();
    // `proc ::myns::greet {} {}` renamed to `hello` should
    // rewrite the declaration's name span to
    // `::myns::hello` (keeping the namespace prefix), not
    // just `hello` (which would clobber the prefix). Without the
    // `namespace eval` tclsh 8.4-9.1 refuse the proc: `can't create
    // procedure "::myns::greet": unknown namespace`.
    let src = "namespace eval ::myns {}\nproc ::myns::greet {} {}\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        14,
        "hello",
        &analysis,
        None,
    );
    assert!(!edits.is_empty(), "{edits:?}");
    assert!(
        edits.iter().any(|e| e.new_text == "::myns::hello"),
        "expected qualified replacement at decl, got {:?}",
        edits.iter().map(|e| &e.new_text).collect::<Vec<_>>(),
    );
}

// Source test: rename::tests::commands::rename_namespaced_proc_rewrites_call_sites_appropriately
#[test]
fn rename_022_rename_namespaced_proc_rewrites_call_sites_appropriately() {
    crate::install_surfaces();
    // Source has both a qualified call (`::myns::greet`)
    // and a short call (`greet` inside a `namespace eval`
    // block).  The qualified call gets the qualified
    // replacement; the short call gets the short
    // replacement. The namespace must exist before the `proc` (see
    // `rename_namespaced_proc_keeps_namespace_prefix_at_decl`).
    let src = "namespace eval ::myns {}\n\
                   proc ::myns::greet {} {}\n\
                   ::myns::greet\n\
                   namespace eval ::myns {\n\
                       greet\n\
                   }\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        14,
        "hello",
        &analysis,
        None,
    );
    let replacements: Vec<&str> = edits.iter().map(|e| e.new_text.as_str()).collect();
    // Should include both `::myns::hello` (qualified) and
    // `hello` (short).
    assert!(
        replacements.contains(&"::myns::hello"),
        "expected `::myns::hello` somewhere; got {replacements:?}",
    );
    assert!(
        replacements.contains(&"hello"),
        "expected `hello` somewhere; got {replacements:?}",
    );
}

// Source test: rename::tests::commands::rename_proc_includes_decl_and_calls
#[test]
fn rename_023_rename_proc_includes_decl_and_calls() {
    crate::install_surfaces();
    let src = "proc greet {} {}\ngreet\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        6,
        "hi",
        &analysis,
        None,
    );
    assert_ne!(edits, [] as [tcl_lsp_core::rename::TextEdit; 0]);
    assert!(edits.iter().all(|e| e.new_text == "hi"));
    // First edit is the declaration on line 0 col 5.
    assert_eq!(edits[0].range.start_line, 0);
    assert_eq!(edits[0].range.start_character, 5);
}

// Source test: rename::tests::commands::rename_proc_leaves_a_method_call_that_oo_helpers_shadows
#[test]
fn rename_024_rename_proc_leaves_a_method_call_that_oo_helpers_shadows() {
    crate::install_surfaces();
    let source = "proc ::oo::Helpers::helper {} {return helpers}\n\
                      proc helper {} {return global}\n\
                      oo::class create C {\n    method m {} {set r [helper]}\n}\n";
    if let Ok(edits) = rename_at_8_6(source, 1, 5, "renamed") {
        assert_eq!(
            apply_edits(source, &edits),
            "proc ::oo::Helpers::helper {} {return helpers}\n\
                 proc renamed {} {return global}\n\
                 oo::class create C {\n    method m {} {set r [helper]}\n}\n"
        );
    }
}

// Source test: rename::tests::commands::rename_proc_refuses_names_the_method_lookup_reaches_first
#[test]
fn rename_025_rename_proc_refuses_names_the_method_lookup_reaches_first() {
    crate::install_surfaces();
    for (source, new_name) in [
        (
            "proc ::oo::Helpers::renamed {} {return helpers}\n\
                 proc helper {} {return global}\n\
                 oo::class create C {\n    method m {} {set r [helper]}\n}\n",
            "renamed",
        ),
        (
            "proc helper {} {return global}\n\
                 oo::class create C {\n    method m {} {set r [helper]}\n}\n",
            "my",
        ),
        (
            "proc helper {} {return global}\n\
                 oo::class create C {\n    \
                 method m {} {proc renamed {} {return local}; return [helper]}\n}\n",
            "renamed",
        ),
    ] {
        let line = u32::from(source.starts_with("proc ::oo"));
        let result = rename_at_8_6(source, line, 5, new_name);
        assert!(
            !matches!(&result, Ok(edits) if !edits.is_empty()),
            "{source}: {result:?}"
        );
    }
}

// Source test: rename::tests::commands::rename_proc_rejected_on_existing_proc_collision
#[test]
fn rename_026_rename_proc_rejected_on_existing_proc_collision() {
    crate::install_surfaces();
    let src = "proc greet {} {}\nproc hello {} {}\ngreet\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        6,
        "hello",
        &analysis,
        None,
    );
    assert!(edits.is_empty(), "proc collision not rejected: {edits:?}");
}

// Source test: rename::tests::commands::rename_proc_rewrites_a_call_in_a_method_conditional_body
#[test]
fn rename_027_rename_proc_rewrites_a_call_in_a_method_conditional_body() {
    crate::install_surfaces();
    let source = "proc helper {} {return h}\n\
                      oo::class create C {\n    method m {} {if {1} {helper}}\n}\n";
    let edits = rename_at_8_6(source, 0, 5, "renamed").unwrap();
    assert_eq!(
        apply_edits(source, &edits),
        "proc renamed {} {return h}\n\
             oo::class create C {\n    method m {} {if {1} {renamed}}\n}\n"
    );
}

// Source test: rename::tests::commands::rename_proc_rewrites_calls_in_method_and_constructor_bodies
#[test]
fn rename_028_rename_proc_rewrites_calls_in_method_and_constructor_bodies() {
    crate::install_surfaces();
    let source = "proc helper {} {return h}\n\
                      oo::class create C {\n    constructor {} {helper}\n    \
                      method m {} {set r [helper]}\n}\n\
                      C new\n";
    let edits = rename_at_8_6(source, 0, 5, "renamed").unwrap();
    assert_eq!(
        apply_edits(source, &edits),
        "proc renamed {} {return h}\n\
             oo::class create C {\n    constructor {} {renamed}\n    \
             method m {} {set r [renamed]}\n}\n\
             C new\n"
    );
}

// Source test: rename::tests::commands::rename_rewrites_bare_calls_to_a_proc_installed_into_oo_helpers
#[test]
fn rename_029_rename_rewrites_bare_calls_to_a_proc_installed_into_oo_helpers() {
    crate::install_surfaces();
    // Renaming `::oo::Helpers::classvar` must rewrite the bare `classvar
    // hits` call site inside the method body as well as the declaration.
    // A declaration-only edit set leaves that call pointed at a
    // nonexistent name, and the next invocation crashes with "invalid
    // command name" — while the tool reports a complete, safe rename.
    let src = "proc ::oo::Helpers::classvar {name} {\n    set ns [uplevel 1 {my getONSClass}]\n    tailcall namespace upvar $ns $name $name\n}\noo::class create Counter {\n    variable _label\n    constructor {label} { set _label $label }\n    method getONSClass {} { return [self class] }\n    method bump {} {\n        classvar hits\n        incr hits\n        return \"$_label:$hits\"\n    }\n}\n";
    let analysis = analyse(src);
    // Cursor on the `classvar` declaration (line 0, col 20).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        20,
        "renamedClassvar",
        &analysis,
        None,
    );
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    assert!(lines.contains(&0), "decl missing: {edits:?}");
    assert!(
        lines.contains(&9),
        "the bare classvar call site inside the method body must be rewritten too: {edits:?}"
    );
    // The qualified declaration gets the qualified replacement; the
    // bare call site gets the short replacement — same convention as
    // any other namespaced-proc rename.
    let replacements: Vec<&str> = edits.iter().map(|e| e.new_text.as_str()).collect();
    assert!(
        replacements.contains(&"::oo::Helpers::renamedClassvar"),
        "expected the qualified replacement at decl; got {replacements:?}"
    );
    assert!(
        replacements.contains(&"renamedClassvar"),
        "expected the short replacement at the bare call site; got {replacements:?}"
    );
}

// Source test: rename::tests::commands::rename_rewrites_the_renames_own_old_word_too
#[test]
fn rename_030_rename_rewrites_the_renames_own_old_word_too() {
    crate::install_surfaces();
    // TP — a rename that skips this occurrence is worse than a no-op: the
    // edit set leaves a genuine `rename OLD ""` pointing at a nonexistent
    // command, so the script fails at runtime with "can't delete ...:
    // command doesn't exist" and no diagnostic anywhere.
    let src =
        "proc helperFunc {x} { return [expr {$x * 2}] }\nhelperFunc 21\nrename helperFunc \"\"\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        6,
        "newName",
        &analysis,
        None,
    );
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    assert_eq!(edits.len(), 3, "{edits:?}");
    assert!(lines.contains(&0), "decl missing: {edits:?}");
    assert!(lines.contains(&1), "call site missing: {edits:?}");
    assert!(
        lines.contains(&2),
        "the rename statement's own OLD word must be rewritten too: {edits:?}"
    );
    assert!(edits.iter().all(|e| e.new_text == "newName"));
}

// Source test: rename::tests::commands::rename_top_level_proc_uses_short_form_at_decl
#[test]
fn rename_031_rename_top_level_proc_uses_short_form_at_decl() {
    crate::install_surfaces();
    // For a top-level proc (`proc greet {} {}` →
    // `proc.qualified_name == "::greet"`, no enclosing
    // namespace prefix), the declaration rewrite stays
    // unqualified (`hello`, not `::hello`).
    let src = "proc greet {} {}\ngreet\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        6,
        "hello",
        &analysis,
        None,
    );
    assert!(
        edits.iter().any(|e| e.new_text == "hello"),
        "expected short `hello` at decl; got {:?}",
        edits.iter().map(|e| &e.new_text).collect::<Vec<_>>(),
    );
    // No qualified `::hello` rewrites either — the source
    // never uses a qualified call.
    assert!(
        edits.iter().all(|e| e.new_text == "hello"),
        "expected every edit to be `hello`; got {:?}",
        edits.iter().map(|e| &e.new_text).collect::<Vec<_>>(),
    );
}

// Source test: rename::tests::commands::rename_unknown_word_empty
#[test]
fn rename_032_rename_unknown_word_empty() {
    crate::install_surfaces();
    let src = "puts hello\n";
    let analysis = analyse(src);
    assert_eq!(
        rename(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            6,
            "x",
            &analysis,
            None
        ),
        [] as [tcl_lsp_core::rename::TextEdit; 0]
    );
}

// Source test: rename::tests::commands::renaming_a_class_used_as_a_map_target_does_not_rewrite_the_subcommand_word_1281
#[test]
fn rename_033_renaming_a_class_used_as_a_map_target_does_not_rewrite_the_subcommand_word_1281() {
    crate::install_surfaces();
    let src = "oo::class create ::Widget { method draw {} {} }\n\
                   namespace ensemble create -command ::app -map {make ::Widget}\n\
                   ::app make new\n";
    // `::app make new` dispatches to `::Widget new` (tclsh 8.6–9.1); a
    // bare `::app make` is a `wrong # args` error, not a call of the class.
    let analysis = analyse(src);
    // Cursor on the `::Widget` of the class declaration (line 0, col 17).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        0,
        17,
        "Panel",
        &analysis,
        None,
    );
    let applied = apply_edits(src, &edits);
    // The declaration keeps its written `::` qualifier and replaces only
    // the tail; `oo::class create ::Panel` with `-map {make ::Panel}`
    // prints `drawn ::Panel` on tclsh 8.6, 9.0 and 9.1.
    assert!(
        applied.contains("oo::class create ::Panel"),
        "the class declaration must be renamed: {applied}"
    );
    assert!(
        applied.contains("-map {make ::Panel}"),
        "the -map value names the class and must follow it: {applied}"
    );
    assert!(
        applied.contains("::app make new\n"),
        "the -map key is arbitrary and must be left alone: {applied}"
    );
}

// Source test: rename::tests::commands::renaming_a_map_target_does_not_rewrite_the_subcommand_word_1281
#[test]
fn rename_034_renaming_a_map_target_does_not_rewrite_the_subcommand_word_1281() {
    crate::install_surfaces();
    let src = "namespace eval ::app::widget {}\n\
                   proc ::app::widget::Show {} { return \"showing\" }\n\
                   namespace ensemble create -command ::app::widget \
                   -map {show ::app::widget::Show}\n\
                   puts [::app::widget show]\n";
    let analysis = analyse(src);
    // Cursor on the `Show` of the declaration (line 1, col 20).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        20,
        "Display",
        &analysis,
        None,
    );
    let applied = apply_edits(src, &edits);
    assert!(
        applied.contains("proc ::app::widget::Display {}"),
        "the declaration must be renamed: {applied}"
    );
    assert!(
        applied.contains("-map {show ::app::widget::Display}"),
        "the -map value names the target and must follow it: {applied}"
    );
    assert!(
        applied.contains("puts [::app::widget show]"),
        "the -map key is arbitrary and must be left alone: {applied}"
    );
}

// Source test: rename::tests::commands::renaming_a_subcommands_target_still_rewrites_the_subcommand_word_1281
#[test]
fn rename_035_renaming_a_subcommands_target_still_rewrites_the_subcommand_word_1281() {
    crate::install_surfaces();
    let src = "namespace eval ::app::widget {\n    \
                   proc alpha {} { return \"alpha!\" }\n    \
                   namespace ensemble create -command ::app::widget \
                   -subcommands {alpha}\n\
                   }\n\
                   puts [::app::widget alpha]\n";
    let analysis = analyse(src);
    // Cursor on the `alpha` of the declaration (line 1, col 9).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        9,
        "beta",
        &analysis,
        None,
    );
    let applied = apply_edits(src, &edits);
    assert!(
        applied.contains("proc beta {}"),
        "the declaration must be renamed: {applied}"
    );
    assert!(
        applied.contains("-subcommands {beta}"),
        "the -subcommands entry is the target's tail: {applied}"
    );
    assert!(
        applied.contains("puts [::app::widget beta]"),
        "the dispatch word must follow the target under -subcommands: {applied}"
    );
}

// Source test: rename::tests::member_hazards::fn_guard_a_fully_tracked_member_renames_from_every_trigger_position
#[test]
fn rename_036_fn_guard_a_fully_tracked_member_renames_from_every_trigger_position() {
    crate::install_surfaces();
    let analysis = analyse(IDX79_SAFE);
    for (line, character, what) in [
        (1, 11, "the `method X` declaration"),
        (2, 31, "the `my X` dispatch"),
        (3, 11, "the `export X Get` bareword"),
        (6, 9, "the tracked `[$v X]` call site"),
    ] {
        let edits = rename_with_diagnosis(
            IDX79_SAFE,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            line,
            character,
            "GetX",
            &analysis,
            None,
        )
        .unwrap_or_else(|err| panic!("{what} must not refuse: {}", err.reason));
        let applied = apply_edits(IDX79_SAFE, &edits);
        assert!(
            applied.contains("method GetX {}"),
            "{what}: declaration must rename: {applied}"
        );
        assert!(
            applied.contains("[my GetX]"),
            "{what}: the `my` dispatch must rename: {applied}"
        );
        assert!(
            applied.contains("export GetX Get"),
            "{what}: the export word must rename: {applied}"
        );
        assert!(
            !applied.contains(" X]") && !applied.contains("method X "),
            "{what}: no occurrence of the old name may survive: {applied}"
        );
    }
}

// Source test: rename::tests::member_hazards::fp_rename_refuses_the_untracked_receiver_dispatch
#[test]
fn rename_037_fp_rename_refuses_the_untracked_receiver_dispatch() {
    crate::install_surfaces();
    let src = "oo::class create Vector3d {\n\
                   \x20   variable _x\n\
                   \x20   constructor {args} {\n\
                   \x20       set other [lindex $args 0]\n\
                   \x20       set _x [$other X]\n\
                   \x20   }\n\
                   \x20   method X {} { return $_x }\n\
                   }\n";
    let analysis = analyse(src);
    let err = rename_with_diagnosis(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        6,
        11,
        "GetX",
        &analysis,
        None,
    )
    .expect_err("idx 79's shape must refuse");
    assert!(err.reason.contains("not tracked"), "{}", err.reason);
    assert!(err.range.is_some(), "the refusal must point at the site");
    // And the plain entry point must produce no edits at all — never a
    // partial set.
    assert_eq!(
        rename(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            6,
            11,
            "GetX",
            &analysis,
            None
        ),
        [] as [tcl_lsp_core::rename::TextEdit; 0]
    );
}

// Source test: rename::tests::member_hazards::fp_rename_refuses_the_untracked_receiver_from_every_trigger_position
#[test]
fn rename_038_fp_rename_refuses_the_untracked_receiver_from_every_trigger_position() {
    crate::install_surfaces();
    let analysis = analyse(IDX79_HAZARD);
    for (line, character, what) in [
        (4, 23, "the untracked `[$other X]` call site"),
        (6, 11, "the `method X` declaration"),
        (8, 11, "the `export X Get` bareword"),
    ] {
        let err = rename_with_diagnosis(
            IDX79_HAZARD,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            line,
            character,
            "GetX",
            &analysis,
            None,
        )
        .map_or_else(
            |err| err,
            |edits| panic!("{what} must refuse; it returned {edits:?} instead"),
        );
        assert!(
            err.reason.contains("not tracked"),
            "{what}: the refusal must name the untracked receiver, got {}",
            err.reason
        );
        assert!(
            rename(
                IDX79_HAZARD,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
                line,
                character,
                "GetX",
                &analysis,
                None
            )
            .is_empty(),
            "{what} must never yield a partial edit set"
        );
    }
}

// Source test: rename::tests::member_hazards::rename_rewrites_a_method_return_captured_dispatch_site
#[test]
fn rename_039_rename_rewrites_a_method_return_captured_dispatch_site() {
    crate::install_surfaces();
    // `b` is typed only by the object-type lattice's method-return edge,
    // which makes the site a proven `::B` dispatch rather than an
    // untracked receiver: the rename proceeds and rewrites it.
    let src = "oo::class create A { method make {} { ::return [::B new] } }\n\
                   oo::class create B { method greet {} { ::return \"hi\" } }\n\
                   set a [A new]\n\
                   set b [$a make]\n\
                   $b greet\n";
    let analysis = analyse(src);
    // Cursor on the `greet` declaration (line 1, col 29).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        29,
        "salute",
        &analysis,
        None,
    );
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    assert!(lines.contains(&1), "declaration edit missing: {edits:?}");
    assert!(
        lines.contains(&4),
        "the lattice-typed `$b greet` call site must be rewritten: {edits:?}"
    );
    let result = apply_edits(src, &edits);
    assert!(
        result.contains("$b salute") && result.contains("method salute"),
        "applied rename must leave a consistent document:\n{result}"
    );
}

// Source test: rename::tests::member_hazards::rename_still_refuses_on_a_genuinely_untracked_receiver
#[test]
fn rename_040_rename_still_refuses_on_a_genuinely_untracked_receiver() {
    crate::install_surfaces();
    // The refusal gate stays honest: a `$x greet` whose receiver has no
    // binding in either map is still the untracked-receiver
    // hazard, so the rename must refuse (empty edit set) rather than
    // leave the site pointing at a dead name.
    let src = "oo::class create B { method greet {} { return \"hi\" } }\n\
                   proc use {x} { $x greet }\n\
                   set b [B new]\n\
                   $b greet\n";
    let analysis = analyse(src);
    // `x` is a proc parameter — the lattice has no caller to type it
    // from, so it stays untracked.
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        28,
        "salute",
        &analysis,
        None,
    );
    assert!(
        edits.is_empty(),
        "an untracked `$x greet` dispatch must keep refusing the rename: {edits:?}"
    );
}

// Source test: rename::tests::member_hazards::tn_object_command_dispatch_is_scoped_to_its_creation_namespace
#[test]
fn rename_041_tn_object_command_dispatch_is_scoped_to_its_creation_namespace() {
    crate::install_surfaces();
    let src = "namespace eval ::a {\n\
                   \x20   oo::class create Factory {\n\
                   \x20       method make {} { return \"a-made\" }\n\
                   \x20   }\n\
                   \x20   Factory create rex\n\
                   \x20   puts [rex make]\n\
                   }\n\
                   namespace eval ::b {\n\
                   \x20   oo::class create Widget {\n\
                   \x20       method make {} { return \"b-made\" }\n\
                   \x20   }\n\
                   \x20   Widget create rex\n\
                   \x20   puts [rex make]\n\
                   }\n";
    let analysis = analyse(src);
    // Cursor on `make` in `::b::Widget`'s declaration.
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        9,
        15,
        "produce",
        &analysis,
        None,
    );
    let applied = apply_edits(src, &edits);
    assert!(
        applied.contains("method produce {} { return \"b-made\" }"),
        "::b's declaration must rename: {applied}"
    );
    assert!(
        applied.contains("method make {} { return \"a-made\" }"),
        "::a's declaration must be untouched: {applied}"
    );
    // `::a`'s own call site must survive verbatim; `::b`'s must rename.
    let a_call = applied
        .split("namespace eval ::b")
        .next()
        .expect("split keeps the ::a half");
    assert!(
        a_call.contains("puts [rex make]"),
        "::a's `rex make` must not be rewritten (issue #981): {applied}"
    );
    assert!(
        applied
            .split("namespace eval ::b")
            .nth(1)
            .is_some_and(|b| b.contains("puts [rex produce]")),
        "::b's own `rex make` must rename (the finding's lost-site half): {applied}"
    );
}

// Source test: rename::tests::member_targets::method_target_abstains_on_a_parameter_sharing_a_method_name
#[test]
fn rename_042_method_target_abstains_on_a_parameter_sharing_a_method_name() {
    crate::install_surfaces();
    let src = "oo::class create Widget {\n    method foo {x} { return $x }\n    method bar {foo} { return $foo }\n}\n";
    let analysis = analyse(src);
    assert_eq!(
        method_target_with_access(src, 2, 16, &analysis),
        None,
        "a parameter word must not resolve to the same-named method"
    );
}

// Source test: rename::tests::member_targets::method_target_abstains_on_an_unlinked_bareword_sibling_call
#[test]
fn rename_043_method_target_abstains_on_an_unlinked_bareword_sibling_call() {
    crate::install_surfaces();
    let src = "oo::class create Widget {\n    method foo {x} { return $x }\n    method bar {} { return [foo 42] }\n}\n";
    let analysis = analyse(src);
    assert_eq!(
        method_target_with_access(src, 2, 28, &analysis),
        None,
        "an un-linked bareword sibling call is not a reference to the method"
    );
}

// Source test: rename::tests::member_targets::method_target_classifies_a_bare_class_receiver_as_a_classmethod
#[test]
fn rename_044_method_target_classifies_a_bare_class_receiver_as_a_classmethod() {
    crate::install_surfaces();
    let src =
        "oo::class create Widget {\n    self { method make {} { return 1 } }\n}\nWidget make\n";
    let analysis = Analyser::new().analyse(src, "tcl9.0").clone();
    assert_eq!(
        method_target_with_access(src, 3, 8, &analysis),
        Some((
            "::Widget".to_owned(),
            "make".to_owned(),
            true,
            tcl_lsp_core::workspace_index::MethodAccess::External
        )),
    );
}

// Source test: rename::tests::member_targets::method_target_does_not_inherit_a_parents_self_method
#[test]
fn rename_045_method_target_does_not_inherit_a_parents_self_method() {
    crate::install_surfaces();
    let src = concat!(
        "oo::class create Widget {\n",
        "    self { method make {} { return 1 } }\n",
        "}\n",
        "oo::class create Gadget {\n",
        "    superclass Widget\n",
        "}\n",
        "Gadget make\n",
    );
    let analysis = Analyser::new().analyse(src, "tcl9.0").clone();
    let target = method_target_with_access(src, 6, 8, &analysis);
    assert!(
        target.is_none_or(|(_, _, is_classmethod, _)| !is_classmethod),
        "an inherited `self method` is not the subclass's classmethod",
    );
}

// Source test: rename::tests::member_targets::method_target_falls_through_when_the_class_side_lacks_the_member
#[test]
fn rename_046_method_target_falls_through_when_the_class_side_lacks_the_member() {
    crate::install_surfaces();
    let src = "oo::class create Widget {\n    method make {} { return 1 }\n}\nWidget make\n";
    let analysis = analyse(src);
    assert_eq!(
        method_target_with_access(src, 3, 8, &analysis),
        Some((
            "::Widget".to_owned(),
            "make".to_owned(),
            false,
            tcl_lsp_core::workspace_index::MethodAccess::External
        )),
    );
}

// Source test: rename::tests::member_targets::method_target_fires_on_a_linked_bareword_call
#[test]
fn rename_047_method_target_fires_on_a_linked_bareword_call() {
    crate::install_surfaces();
    let src = "oo::class create Widget {\n    constructor {} { link foo }\n    method foo {x} { return $x }\n    method bar {} { return [foo 42] }\n}\n";
    let analysis = Analyser::new().analyse(src, "tcl9.0").clone();
    let target = method_target_with_access(src, 3, 28, &analysis);
    assert_eq!(
        target,
        Some((
            "::Widget".to_owned(),
            "foo".to_owned(),
            false,
            tcl_lsp_core::workspace_index::MethodAccess::Internal
        )),
        "a linked bareword sibling call must resolve to the member"
    );
}

// Source test: rename::tests::member_targets::method_target_fires_on_the_members_own_declaration_name
#[test]
fn rename_048_method_target_fires_on_the_members_own_declaration_name() {
    crate::install_surfaces();
    let src = "oo::class create Widget {\n    method foo {x} { return $x }\n    method bar {} { return [foo 42] }\n}\n";
    let analysis = analyse(src);
    let target = method_target_with_access(src, 1, 11, &analysis);
    assert_eq!(
        target,
        Some((
            "::Widget".to_owned(),
            "foo".to_owned(),
            false,
            tcl_lsp_core::workspace_index::MethodAccess::Internal
        )),
        "cursor on the `foo` declaration must resolve to Widget's `foo`"
    );
}

// Source test: rename::tests::member_targets::method_target_keeps_an_object_handle_receiver_instance_side
#[test]
fn rename_049_method_target_keeps_an_object_handle_receiver_instance_side() {
    crate::install_surfaces();
    let src = "oo::class create Widget {\n    method make {} { return 1 }\n}\nset w [Widget new]\n$w make\n";
    let analysis = analyse(src);
    assert_eq!(
        method_target_with_access(src, 4, 4, &analysis),
        Some((
            "::Widget".to_owned(),
            "make".to_owned(),
            false,
            tcl_lsp_core::workspace_index::MethodAccess::External
        )),
    );
}

// Source test: rename::tests::member_targets::untargeted_member_target_answers_only_inside_the_class_body
#[test]
fn rename_050_untargeted_member_target_answers_only_inside_the_class_body() {
    crate::install_surfaces();
    let analysis = analyse(IDX79_HAZARD);
    let at = |line: u32, ch: u32| lsp_offset(IDX79_HAZARD, line, ch);
    assert_eq!(
        untargeted_member_rename_target(&analysis, "X", at(8, 11)),
        Some(("::Vector3d".to_owned(), "X".to_owned(), false)),
        "the export bareword names the member"
    );
    assert_eq!(
        untargeted_member_rename_target(&analysis, "X", at(4, 23)),
        Some(("::Vector3d".to_owned(), "X".to_owned(), false)),
        "the untracked call site's method word names the member"
    );
    assert_eq!(
        untargeted_member_rename_target(&analysis, "other", at(4, 18)),
        None,
        "a word that names no member of the enclosing class must abstain"
    );
    assert_eq!(
        untargeted_member_rename_target(&analysis, "X", 0),
        None,
        "outside any class body there is no member to resolve"
    );
}
