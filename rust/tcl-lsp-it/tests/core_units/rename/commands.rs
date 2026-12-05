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

use super::*;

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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
    use tcl_ide_workspace::workspace_index::WorkspaceIndex;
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
    use tcl_ide_workspace::workspace_index::WorkspaceIndex;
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
    use tcl_ide_workspace::workspace_index::WorkspaceIndex;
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
    let refs = tcl_ide_nav::references::references(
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
    let refs = tcl_ide_nav::references::references(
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
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
    let prepared = prepare_rename(source, 0, 7, &analysis).unwrap();
    assert_eq!(prepared.placeholder, "p\\uD800");
    let profile = tcl_catalogue::profile_for_dialect("tcl8.6");
    let edits = rename_with_diagnosis(
        source,
        profile,
        0,
        7,
        "changed",
        crate::rename_host::rename_analysis(&analysis),
        None,
    )
    .unwrap();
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
        rename_with_diagnosis(
            "# displaced\n",
            profile,
            0,
            5,
            "changed",
            crate::rename_host::rename_analysis(&analysis),
            None
        )
        .is_err()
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
        Some(r.facts()),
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
            crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
        None,
    );
    assert_ne!(edits, [] as [tcl_ide_edit::rename::TextEdit; 0]);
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
            crate::rename_host::rename_analysis(&analysis),
            None
        ),
        [] as [tcl_ide_edit::rename::TextEdit; 0]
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
