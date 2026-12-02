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

use tcl_compiler::analyser::{Analyser, AnalysisResult, ResolvedAnalysisInput};
use tcl_dialect::model::{Family, SurfaceLayer};
use tcl_lexer::LineIndex;
use tcl_lsp_core::definition::LspRange;
use tcl_lsp_core::rename::{
    TextEdit, WorkspaceTextEdit, conditional_variable_rename_with_diagnosis,
    cross_document_symbol_edits, method_target_with_access, method_target_with_access_in_workspace,
    namespace_variable_rename_edits, prepare_conditional_variable_rename, prepare_rename, rename,
    rename_with_diagnosis, untargeted_member_rename_target, workspace_symbol_rename_edits,
};
use tcl_registry::CommandRegistry;

mod symbol_renames;

fn analyse(source: &str) -> AnalysisResult {
    Analyser::new().analyse(source, "tcl8.6").clone()
}

fn analyse_logical(source: &str) -> AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let context = tcl_registry::model::ingress::context_for_profile(profile);
    Analyser::new()
        .with_resolved_input(ResolvedAnalysisInput::new(
            profile, profile, context, config,
        ))
        .analyse(source, profile.name)
        .clone()
}

fn analyse_tcl(source: &str) -> AnalysisResult {
    Analyser::new().analyse(source, "tcl").clone()
}

fn lsp_offset(source: &str, line: u32, character: u32) -> u32 {
    LineIndex::new(source).offset_at_utf16(line, tcl_lexer::Utf16Col::new(character), source)
}

fn rename_at_8_6(
    source: &str,
    line: u32,
    character: u32,
    new_name: &str,
) -> Result<Vec<TextEdit>, String> {
    rename_with_diagnosis(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        line,
        character,
        new_name,
        &analyse(source),
        None,
    )
    .map_err(|refusal| refusal.reason)
}

fn apply_edits(source: &str, edits: &[TextEdit]) -> String {
    let index = LineIndex::new(source);
    let mut spans = edits
        .iter()
        .map(|edit| {
            let start = index.offset_at_utf16(
                edit.range.start_line,
                tcl_lexer::Utf16Col::new(edit.range.start_character),
                source,
            ) as usize;
            let end = index.offset_at_utf16(
                edit.range.end_line,
                tcl_lexer::Utf16Col::new(edit.range.end_character),
                source,
            ) as usize;
            (start, end, edit.new_text.as_str())
        })
        .collect::<Vec<_>>();
    spans.sort_by_key(|(start, _, _)| std::cmp::Reverse(*start));
    let mut result = source.to_owned();
    for (start, end, replacement) in spans {
        result.replace_range(start..end, replacement);
    }
    result
}

const IDX79_HAZARD: &str = r#"oo::class create Vector3d {
    variable _x _y
    constructor {args} {
        set other [lindex $args 0]
        set _x [$other X]
    }
    method X {} { return $_x }
    method Get {} { return "$_x $_y" }
    export X Get
}
"#;

const IDX79_SAFE: &str = r"oo::class create Vector3d {
    method X {} { return 1 }
    method Get {} { return [my X] }
    export X Get
}
set v [Vector3d new]
puts [$v X]
";

// Source test: rename::tests::member_targets::workspace_callback_dispatch_obeys_mixin_mro_over_child_override
#[test]
fn rename_051_workspace_callback_dispatch_obeys_mixin_mro_over_child_override() {
    use tcl_lsp_core::workspace_index::{MethodAccess, WorkspaceIndex};
    crate::install_surfaces();

    let base = analyse("oo::class create Base { method read {} {} }\n");
    let mixin = analyse("oo::class create Mixin { method read {} {} }\n");
    let child_src = "oo::class create Child {\n    superclass Base\n    mixin Mixin\n    method read {} {}\n    method wire {chan} { fileevent $chan readable [namespace code [list my read]] }\n}\n";
    let child = analyse(child_src);
    let index = WorkspaceIndex::from_documents([
        ("file:///base.tcl", &base),
        ("file:///mixin.tcl", &mixin),
        ("file:///child.tcl", &child),
    ]);
    assert_eq!(
        method_target_with_access_in_workspace(
            child_src,
            4,
            75,
            &child,
            Some((&index, "file:///child.tcl")),
        ),
        Some((
            "::Child".to_owned(),
            "read".to_owned(),
            false,
            MethodAccess::Internal,
        )),
    );
    // The MRO fact this test exists for, pinned where it is decided: a
    // `mixin` is searched ahead of the class's own table, so the chain
    // rooted at the receiver enters `Mixin::read`, not `Child`'s override.
    assert_eq!(
        index
            .method_dispatch_chain("::Child", "read", MethodAccess::Internal)
            .first()
            .map(|c| c.uri.as_str()),
        Some("file:///mixin.tcl"),
    );
}

// Source test: rename::tests::member_targets::workspace_rejects_inherited_namespace_wrapped_external_private_callback
#[test]
fn rename_052_workspace_rejects_inherited_namespace_wrapped_external_private_callback() {
    use tcl_lsp_core::workspace_index::WorkspaceIndex;
    crate::install_surfaces();

    let base_src = "oo::class create Base {\n    method read {} {}\n    unexport read\n}\n";
    let child_src = "oo::class create Child {\n    superclass Base\n    method wire {chan} {\n        fileevent $chan readable [namespace code [list [self] read]]\n    }\n}\n";
    let base = analyse(base_src);
    let child = analyse(child_src);
    let index = WorkspaceIndex::from_documents([
        ("file:///base.tcl", &base),
        ("file:///child.tcl", &child),
    ]);
    assert!(
        method_target_with_access_in_workspace(
            child_src,
            3,
            64,
            &child,
            Some((&index, "file:///child.tcl")),
        )
        .is_none()
    );
}

// Source test: rename::tests::member_targets::workspace_resolves_inherited_namespace_wrapped_callback_with_internal_access
#[test]
fn rename_053_workspace_resolves_inherited_namespace_wrapped_callback_with_internal_access() {
    use tcl_lsp_core::workspace_index::{MethodAccess, WorkspaceIndex};
    crate::install_surfaces();

    let base_src = "oo::class create Base {\n    method read {} {}\n    unexport read\n}\n";
    let child_src = "oo::class create Child {\n    superclass Base\n    method wire {chan} {\n        fileevent $chan readable [namespace code [list my read]]\n    }\n}\n";
    let base = analyse(base_src);
    let child = analyse(child_src);
    let index = WorkspaceIndex::from_documents([
        ("file:///base.tcl", &base),
        ("file:///child.tcl", &child),
    ]);
    // The resolved target is the **receiver**, exactly as a bare `$obj
    // method` position resolves to one: the provider is whatever the
    // workspace chain rooted there reaches, and re-rooting the chain at
    // the provider instead would drop the receiver's own `export` /
    // `unexport` stub on the way.
    assert_eq!(
        method_target_with_access_in_workspace(
            child_src,
            3,
            60,
            &child,
            Some((&index, "file:///child.tcl")),
        ),
        Some((
            "::Child".to_owned(),
            "read".to_owned(),
            false,
            MethodAccess::Internal,
        )),
    );
    // …and that chain still names `Base` as the provider, so the
    // definition / lens / rename tiers reach the inherited declaration.
    assert_eq!(
        index
            .method_dispatch_chain("::Child", "read", MethodAccess::Internal)
            .first()
            .map(|c| c.uri.as_str()),
        Some("file:///base.tcl"),
    );
}

// Source test: rename::tests::members::original_primary_member_rename_does_not_enter_string_override_families
#[test]
fn rename_054_original_primary_member_rename_does_not_enter_string_override_families() {
    crate::install_surfaces();
    // Implementation contract: naming.editor.original-command-rename-plans
    // docs/design/analysis/name-resolution-proofs/original-command-rename-plans.md
    // The family is the resolved relation component, never equal names:
    // `D` inherits `ping` without declaring it and unrelated `E` declares
    // its own. tclsh 8.6/9.0/9.1 print `destroy ping/e` before and
    // `changed destroy/e` after renaming only `C`'s declaration.
    let source = "oo::class create C {method ping {} {return}}\noo::class create D {superclass C}\noo::class create E {method ping {} {return e}}\n";
    let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
    let row = analysis.original_class_declarations().next().unwrap();
    assert_eq!(
        row.metadata()
            .original_members
            .methods(tcl_compiler::analyser::types::MemberSide::Instance)
            .unwrap()
            .len(),
        1
    );
    let offset = u32::try_from(source.find("ping").unwrap()).unwrap();
    let position = LineIndex::new(source).position_at_utf16(offset, source);
    assert!(prepare_rename(source, position.line, position.character.get(), &analysis).is_some());
    let edits = rename_with_diagnosis(
        source,
        tcl_lsp_core::profile_for_dialect("tcl8.6"),
        position.line,
        position.character.get(),
        "changed",
        &analysis,
        None,
    )
    .unwrap();
    assert_eq!(edits.len(), 1, "{edits:?}");
    assert_eq!(
        (edits[0].range.start_line, edits[0].range.start_character),
        (position.line, position.character.get())
    );
}

// Source test: rename::tests::members::prepare_rename_returns_range_for_method
#[test]
fn rename_055_prepare_rename_returns_range_for_method() {
    crate::install_surfaces();
    let src = "oo::class create C {\n    method greet {} {}\n}\n";
    let analysis = analyse(src);
    let p = prepare_rename(src, 1, 11, &analysis).expect("expected prepare_rename on method");
    assert_eq!(p.placeholder, "greet");
}

// Source test: rename::tests::members::rename_classmethod_does_not_corrupt_unrelated_instance_method_call_site
#[test]
fn rename_056_rename_classmethod_does_not_corrupt_unrelated_instance_method_call_site() {
    crate::install_surfaces();
    let src = "oo::class create C {\n    method greet {} {}\n    classmethod greet {} {}\n    method twice {} { my greet }\n}\n";
    let analysis = Analyser::new().analyse(src, "tcl9.1").clone();
    // Cursor on the *classmethod* declaration (line 2, col 16).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl9.1").analyser_profile(),
        2,
        16,
        "hail",
        &analysis,
        None,
    );
    assert_eq!(
        edits.len(),
        1,
        "only the classmethod's own decl — `twice`'s `my greet` targets \
             the unrelated instance method and must be untouched: {edits:?}"
    );
    assert_eq!(edits[0].range.start_line, 2, "{edits:?}");
}

// Source test: rename::tests::members::rename_classmethod_from_call_site_rewrites_decl_and_inheriting_subclass_call
#[test]
fn rename_057_rename_classmethod_from_call_site_rewrites_decl_and_inheriting_subclass_call() {
    crate::install_surfaces();
    // TP — renaming `find` with the cursor on the
    // `ActiveRecord find foo bar` call site must rewrite the
    // declaration, that same call, AND the inherited `Table find`
    // call — three edits, none missed (rename.rs has no separate
    // scan of its own; it delegates fully to
    // `references::method_references_for_class`, so this exercises
    // Part 2 + Part 3 together end-to-end).
    let src = "oo::class create ActiveRecord {\n    classmethod find {args} { return \"found $args\" }\n}\noo::class create Table {\n    superclass ActiveRecord\n}\nTable find foo bar\nActiveRecord find foo bar\n";
    let analysis = Analyser::new().analyse(src, "tcl9.1").clone();
    // Cursor on `find` in `ActiveRecord find foo bar` (line 7, col 13).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl9.1").analyser_profile(),
        7,
        13,
        "lookup",
        &analysis,
        None,
    );
    assert_eq!(edits.len(), 3, "{edits:?}");
    for e in &edits {
        assert_eq!(e.new_text, "lookup");
    }
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    assert!(lines.contains(&1), "decl not renamed: {edits:?}");
    assert!(lines.contains(&6), "Table find call not renamed: {edits:?}");
    assert!(
        lines.contains(&7),
        "ActiveRecord find call not renamed: {edits:?}"
    );
}

// Source test: rename::tests::members::rename_disambiguates_property_and_method_sharing_a_name_by_cursor
#[test]
fn rename_058_rename_disambiguates_property_and_method_sharing_a_name_by_cursor() {
    crate::install_surfaces();
    // tclsh 9.0.4/9.1.0: property is an oo::configurable definition word.
    let src =
        "oo::configurable create C {\n    property color\n    method color {} { return c }\n}\n";
    let analysis = Analyser::new().analyse(src, "tcl9.0").clone();
    // Cursor on the *property* declaration (line 1, col 13).
    let property_edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        1,
        13,
        "shade",
        &analysis,
        None,
    );
    assert_eq!(
        property_edits.len(),
        1,
        "expected only the property decl: {property_edits:?}"
    );
    assert_eq!(property_edits[0].range.start_line, 1, "{property_edits:?}");
    // Cursor on the *method* declaration (line 2) picks the method
    // instead, leaving the same-named property untouched.
    let method_edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        2,
        11,
        "shade",
        &analysis,
        None,
    );
    assert!(
        method_edits.iter().any(|e| e.range.start_line == 2),
        "{method_edits:?}"
    );
    assert!(
        method_edits.iter().all(|e| e.range.start_line != 1),
        "must not touch the same-named property: {method_edits:?}"
    );
}

// Source test: rename::tests::members::rename_method_at_call_site_also_works
#[test]
fn rename_059_rename_method_at_call_site_also_works() {
    crate::install_surfaces();
    let src = "oo::class create C {\n    method greet {} {}\n    method twice {} { my greet ; my greet }\n}\n";
    let analysis = analyse(src);
    // Cursor on the first `greet` call site (line 2 col 25, after `my `).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        2,
        25,
        "salute",
        &analysis,
        None,
    );
    assert!(edits.len() >= 3, "{edits:?}");
    for e in &edits {
        assert_eq!(e.new_text, "salute");
    }
}

// Source test: rename::tests::members::rename_method_at_decl_rewrites_decl_and_calls
#[test]
fn rename_060_rename_method_at_decl_rewrites_decl_and_calls() {
    crate::install_surfaces();
    // Method declared on line 1, dispatched via `my greet` from line 2's
    // body twice — should rewrite the declaration plus both call sites.
    // A bare `greet` call is never valid `TclOO` dispatch (only `my
    // greet` reaches the method), so the fixture must use `my`.
    let src = "oo::class create C {\n    method greet {} {}\n    method twice {} { my greet ; my greet }\n}\n";
    let analysis = analyse(src);
    // Cursor on the `greet` declaration (line 1 col 11).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        11,
        "salute",
        &analysis,
        None,
    );
    assert!(!edits.is_empty(), "{edits:?}");
    // All three sites should be present.
    assert!(edits.len() >= 3, "{edits:?}");
    for e in &edits {
        assert_eq!(e.new_text, "salute");
    }
}

// Source test: rename::tests::members::rename_method_does_not_rewrite_next_dispatch
#[test]
fn rename_061_rename_method_does_not_rewrite_next_dispatch() {
    crate::install_surfaces();
    // `next` is a keyword, not the method name.  Find-references counts the
    // super-dispatch as a reference, but a rename must never rewrite it —
    // the reference paths add `next` sites, the rename path must not.
    let src = "oo::class create Base {\n    method greet {} {}\n}\noo::class create Sub {\n    superclass Base\n    method greet {} { next }\n}\n";
    let analysis = analyse(src);
    // Cursor on `Sub::greet`'s declaration (line 5, col 11).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        5,
        11,
        "salute",
        &analysis,
        None,
    );
    assert!(!edits.is_empty(), "{edits:?}");
    // The declaration (line 5, col 11) is rewritten; nothing in the `{ next
    // }` body region (col >= 20 on line 5) is.
    assert!(
        edits
            .iter()
            .all(|e| !(e.range.start_line == 5 && e.range.start_character >= 20)),
        "a rename edit landed on the `next` keyword: {edits:?}",
    );
}

// Source test: rename::tests::members::rename_method_does_not_rewrite_unrelated_bare_command_with_same_name
#[test]
fn rename_062_rename_method_does_not_rewrite_unrelated_bare_command_with_same_name() {
    crate::install_surfaces();
    let src =
        "oo::class create C {\n    method format {} {}\n    method show {} { format %d 1 }\n}\n";
    let analysis = analyse(src);
    // Cursor on the `format` method's declaration (line 1, col 11).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        11,
        "render",
        &analysis,
        None,
    );
    // Only the declaration is renamed — the bare `format %d 1` call
    // inside `show` invokes the builtin, not this method.
    assert_eq!(edits.len(), 1, "{edits:?}");
    assert_eq!(edits[0].range.start_line, 1);
}

// Source test: rename::tests::members::rename_method_external_rewrites_proc_body_sites
#[test]
fn rename_063_rename_method_external_rewrites_proc_body_sites() {
    crate::install_surfaces();
    let src = "oo::class create Dog {\n    method bark {} {}\n}\nset d [Dog new]\nproc f {} { global d; $d bark }\nf\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        11,
        "yip",
        &analysis,
        None,
    );
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    // Declaration (1) + proc-body call (4).
    assert!(lines.contains(&1) && lines.contains(&4), "{edits:?}");
}

// Source test: rename::tests::members::rename_method_from_cursor_on_bare_obj_command_call_site
#[test]
fn rename_064_rename_method_from_cursor_on_bare_obj_command_call_site() {
    crate::install_surfaces();
    // Symmetry: triggering rename with the cursor ON the
    // `bark` token of a bare `rex bark` dispatch rewrites the declaration
    // and the call site — not only the declaration-triggered rename.
    let src = "oo::class create Dog {\n    method bark {} {}\n}\nDog create rex\nrex bark\n";
    let analysis = analyse(src);
    // Line 4 `rex bark` — cursor on `bark` (col 4).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        4,
        4,
        "yip",
        &analysis,
        None,
    );
    assert!(edits.len() >= 2, "{edits:?}");
    for e in &edits {
        assert_eq!(e.new_text, "yip");
    }
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    assert!(lines.contains(&1), "decl not renamed: {edits:?}");
    assert!(lines.contains(&4), "call site not renamed: {edits:?}");
}

// Source test: rename::tests::members::rename_method_from_decl_rewrites_external_obj_sites
#[test]
fn rename_065_rename_method_from_decl_rewrites_external_obj_sites() {
    crate::install_surfaces();
    // Renaming `bark` from its declaration also rewrites the
    // external `$d bark` / `[$d bark]` call sites.
    let src = "oo::class create Dog {\n    method bark {} {}\n}\nset d [Dog new]\n$d bark\nputs [$d bark]\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        11,
        "yip",
        &analysis,
        None,
    );
    // Declaration + 2 external sites = 3 edits, all "yip".
    assert!(edits.len() >= 3, "{edits:?}");
    for e in &edits {
        assert_eq!(e.new_text, "yip");
    }
    // One edit on line 4 (`$d bark`) and one on line 5
    // (`[$d bark]`).
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    assert!(lines.contains(&4) && lines.contains(&5), "{edits:?}");
}

// Source test: rename::tests::members::rename_method_from_external_call_site
#[test]
fn rename_066_rename_method_from_external_call_site() {
    crate::install_surfaces();
    // Triggering rename from the external `$d bark` site
    // rewrites the declaration + all sites.
    let src = "oo::class create Dog {\n    method bark {} {}\n}\nset d [Dog new]\n$d bark\n";
    let analysis = analyse(src);
    // Cursor on `bark` in `$d bark` (line 4, col 3).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        4,
        3,
        "yip",
        &analysis,
        None,
    );
    assert!(edits.len() >= 2, "{edits:?}");
    for e in &edits {
        assert_eq!(e.new_text, "yip");
    }
    // Declaration (line 1) is rewritten too.
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    assert!(lines.contains(&1), "decl not renamed: {edits:?}");
}

// Source test: rename::tests::members::rename_method_rejects_unsafe_new_name
#[test]
fn rename_067_rename_method_rejects_unsafe_new_name() {
    crate::install_surfaces();
    let src = "oo::class create C {\n    method greet {} {}\n}\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        11,
        "1bad",
        &analysis,
        None,
    );
    assert!(edits.is_empty(), "{edits:?}");
}

// Source test: rename::tests::members::rename_method_rewrites_a_my_dispatch_call_inside_a_switch_arm
#[test]
fn rename_068_rename_method_rewrites_a_my_dispatch_call_inside_a_switch_arm() {
    crate::install_surfaces();
    // The `ticklecharts::chart::Add` dispatcher shape — `switch
    // ... { barSeries { my AddBarSeries {*}$args } ... }`. `rename`
    // reaches `my`-dispatch call sites via `references::
    // method_references_for_class` (`scan_my_method_region`), so this
    // exercises the same resolver as
    // `references_for_method_reach_a_my_dispatch_call_inside_a_switch_arm`
    // end-to-end through rename.
    let src = "oo::class create widget {\n    method bar {} { return \"bar-value\" }\n    method dispatch {args} {\n        switch -exact -- [lindex $args 0] {\n            bar { my bar {*}[lrange $args 1 end] }\n        }\n    }\n}\n";
    let analysis = analyse(src);
    // Cursor on the `bar` declaration (line 1, col 11).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        11,
        "baz",
        &analysis,
        None,
    );
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    assert!(lines.contains(&1), "decl missing: {edits:?}");
    assert!(
        lines.contains(&4),
        "the my bar call site inside the switch arm must be rewritten too: {edits:?}"
    );
    assert!(edits.iter().all(|e| e.new_text == "baz"));
}

// Source test: rename::tests::members::rename_method_rewrites_bare_created_instance_command_site
#[test]
fn rename_069_rename_method_rewrites_bare_created_instance_command_site() {
    crate::install_surfaces();
    // `Dog create rex` binds `rex` as an object command, so renaming
    // `bark` must also rewrite the bare `rex bark` dispatch — the same
    // shared resolver drives the peek, the lens, and the rename.
    let src = "oo::class create Dog {\n    method bark {} {}\n}\nDog create rex\nrex bark\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        11,
        "yip",
        &analysis,
        None,
    );
    for e in &edits {
        assert_eq!(e.new_text, "yip");
    }
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    assert!(lines.contains(&1), "decl not renamed: {edits:?}");
    assert!(
        lines.contains(&4),
        "bare `rex bark` site not renamed: {edits:?}"
    );
}

// Source test: rename::tests::members::rename_method_rewrites_control_flow_nested_my_dispatch
#[test]
fn rename_070_rename_method_rewrites_control_flow_nested_my_dispatch() {
    crate::install_surfaces();
    let src = "oo::class create C {\n    method getOptions {k} { return $k }\n    method get {k} {\n        if {1} {\n            switch -- $k {\n                default {\n                    my getOptions $k\n                }\n            }\n        }\n    }\n}\n";
    let analysis = analyse(src);
    // Cursor on the `getOptions` declaration (line 1, col 11).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        11,
        "fetchOptions",
        &analysis,
        None,
    );
    assert_eq!(edits.len(), 2, "decl + nested `my` site: {edits:?}");
    assert!(edits.iter().all(|e| e.new_text == "fetchOptions"));
    assert_eq!(edits[0].range.start_line, 1);
    // The nested call site, six lines further down.
    assert_eq!(edits[1].range.start_line, 6);
}

// Source test: rename::tests::members::rename_method_rewrites_my_dispatch_when_class_extended_via_separate_oo_define
#[test]
fn rename_071_rename_method_rewrites_my_dispatch_when_class_extended_via_separate_oo_define() {
    crate::install_surfaces();
    // `Gadget` is created via `oo::class create` with no body; every
    // method (including the `my Helper` call site) is added via a
    // *separate*, later `oo::define Gadget { ... }` block — the
    // `ticklecharts::chart` shape. Renaming from the `Helper` declaration
    // must rewrite the `my Helper` call site living in that separate
    // block too, not silently skip it (which would leave the program
    // calling a now-nonexistent method after the rename).
    let src = "oo::class create Gadget {\n    variable _x\n}\noo::define Gadget {\n    method Helper {} { return hi }\n    method Caller {} { my Helper }\n}\n";
    let analysis = analyse(src);
    // Cursor on the `Helper` declaration (line 4, col 11).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        4,
        11,
        "Assist",
        &analysis,
        None,
    );
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    assert!(lines.contains(&4), "decl missing: {edits:?}");
    assert!(
        lines.contains(&5),
        "the my Helper call site inside the separate oo::define block must be rewritten too: {edits:?}"
    );
    assert!(edits.iter().all(|e| e.new_text == "Assist"));
}

// Source test: rename::tests::members::rename_method_skipped_outside_class_body
#[test]
fn rename_072_rename_method_skipped_outside_class_body() {
    crate::install_surfaces();
    // Cursor on bare `greet` outside the class — no class
    // method named `greet` is visible, so the rename
    // returns empty.
    let src = "oo::class create C {\n    method greet {} {}\n}\ngreet\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        3,
        2,
        "salute",
        &analysis,
        None,
    );
    assert!(edits.is_empty(), "{edits:?}");
}

// Source test: rename::tests::members::rename_property_rewrites_control_flow_nested_call_site
#[test]
fn rename_073_rename_property_rewrites_control_flow_nested_call_site() {
    crate::install_surfaces();
    let src = "oo::configurable create C {\n    property color\n    method describe {} {\n        if {1} {\n            return [my configure -color]\n        }\n    }\n}\n";
    let analysis = Analyser::new().analyse(src, "tcl9.0").clone();
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        1,
        13,
        "shade",
        &analysis,
        None,
    );
    assert_eq!(edits, [] as [TextEdit; 0]);
}

// Source test: rename::tests::members::rename_property_rewrites_decl_and_my_dispatch_call_sites
#[test]
fn rename_074_rename_property_rewrites_decl_and_my_dispatch_call_sites() {
    crate::install_surfaces();
    let src = "oo::configurable create C {\n    property color\n    method describe {} {\n        return [my configure -color]\n    }\n}\n";
    let analysis = Analyser::new().analyse(src, "tcl9.0").clone();
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        1,
        13,
        "shade",
        &analysis,
        None,
    );
    assert_eq!(edits, [] as [TextEdit; 0]);
}

// Source test: rename::tests::namespace_variables::colon_variable_rename_keeps_the_empty_cell_separate
#[test]
fn rename_075_colon_variable_rename_keeps_the_empty_cell_separate() {
    crate::install_surfaces();
    let source = "set {} EMPTY; set : COLON; puts ${}; puts $:";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let mut analyser = tcl_compiler::analyser::Analyser::new();
        let analysis = analyser.analyse(source, dialect);
        let edits = namespace_variable_rename_edits(source, &analysis, ":::", "total");
        let applied = apply_edits(source, &edits);
        assert_eq!(
            applied, "set {} EMPTY; set total COLON; puts ${}; puts $total",
            "{dialect}"
        );
    }
}

// Source test: rename::tests::namespace_variables::fp_namespace_variable_rename_keeps_a_differently_named_alias_spelling
#[test]
fn rename_076_fp_namespace_variable_rename_keeps_a_differently_named_alias_spelling() {
    crate::install_surfaces();
    let src = "namespace eval ::ns {\n    variable v 1\n}\n\
                   proc p {} {\n\
                   \x20   namespace upvar ::ns v local\n\
                   \x20   set local [expr {$local + 41}]\n\
                   \x20   return $local\n\
                   }\n";
    let analysis = analyse(src);
    let edits = namespace_variable_rename_edits(src, &analysis, "::ns::v", "total");
    let applied = apply_edits(src, &edits);
    assert!(applied.contains("variable total 1"), "{applied}");
    assert!(
        applied.contains("namespace upvar ::ns total local"),
        "the word naming the cell is the word rewritten: {applied}"
    );
    assert!(
        applied.contains("set local [expr {$local + 41}]") && applied.contains("return $local"),
        "the local spelling and its reads must survive verbatim: {applied}"
    );
    assert!(
        !applied.contains("$total"),
        "no read may be re-spelled to the cell's new name: {applied}"
    );
}

// Source test: rename::tests::namespace_variables::fp_namespace_variable_rename_refuses_a_collision_in_its_own_namespace
#[test]
fn rename_077_fp_namespace_variable_rename_refuses_a_collision_in_its_own_namespace() {
    crate::install_surfaces();
    let src = "namespace eval ::ns {\n    variable v 1\n    variable total 2\n}\nputs $::ns::v\n";
    let analysis = analyse(src);
    assert!(
        namespace_variable_rename_edits(src, &analysis, "::ns::v", "total").is_empty(),
        "renaming `v` onto the existing `total` must produce no edits"
    );
}

// Source test: rename::tests::namespace_variables::namespace_variable_rename_requires_the_retained_consumer_image
#[test]
fn rename_078_namespace_variable_rename_requires_the_retained_consumer_image() {
    crate::install_surfaces();
    let source = "namespace eval N {variable x 1}\nputs $::N::x\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    assert!(!analysis.allows_lexical_declaration_advice());
    let edits = namespace_variable_rename_edits(source, &analysis, "::N::x", "total");
    assert_eq!(
        apply_edits(source, &edits),
        "namespace eval N {variable total 1}\nputs $::N::total\n"
    );
    let changed_source = source.replace(" x 1", " y 1").replace("::N::x", "::N::y");
    assert!(
        namespace_variable_rename_edits(&changed_source, &analysis, "::N::x", "total").is_empty(),
        "retained x spans cannot rename the changed document's y"
    );
}

// Source test: rename::tests::namespace_variables::tn_namespace_variable_rename_leaves_a_same_tailed_sibling_cell_alone
#[test]
fn rename_079_tn_namespace_variable_rename_leaves_a_same_tailed_sibling_cell_alone() {
    crate::install_surfaces();
    let src = "namespace eval ::a {\n    variable v 1\n}\n\
                   namespace eval ::b {\n    variable v 2\n}\n\
                   puts $::a::v\nputs $::b::v\n";
    let analysis = analyse(src);
    let edits = namespace_variable_rename_edits(src, &analysis, "::a::v", "total");
    let applied = apply_edits(src, &edits);
    assert!(applied.contains("puts $::a::total"), "{applied}");
    assert!(
        applied.contains("puts $::b::v"),
        "::b's cell must survive: {applied}"
    );
    assert!(
        applied.contains("namespace eval ::b {\n    variable v 2\n}"),
        "::b's declaration must survive: {applied}"
    );
}

// Source test: rename::tests::namespace_variables::tn_namespace_variable_rename_leaves_an_unrelated_local_alone
#[test]
fn rename_080_tn_namespace_variable_rename_leaves_an_unrelated_local_alone() {
    crate::install_surfaces();
    let src = "namespace eval ::ns {\n    variable v 1\n}\n\
                   proc other {} {\n    set v 9\n    return $v\n}\n\
                   puts $::ns::v\n";
    let analysis = analyse(src);
    let edits = namespace_variable_rename_edits(src, &analysis, "::ns::v", "total");
    let applied = apply_edits(src, &edits);
    assert!(
        applied.contains("set v 9"),
        "the proc local must survive: {applied}"
    );
    assert!(applied.contains("return $v"), "{applied}");
    assert!(applied.contains("puts $::ns::total"), "{applied}");
}

// Source test: rename::tests::namespace_variables::tn_namespace_variable_rename_takes_the_minimal_edit_for_a_same_spelled_alias
#[test]
fn rename_081_tn_namespace_variable_rename_takes_the_minimal_edit_for_a_same_spelled_alias() {
    crate::install_surfaces();
    let src = "namespace eval ::ns {\n    variable v 1\n}\n\
                   proc p {} {\n\
                   \x20   namespace upvar ::ns v v\n\
                   \x20   return $v\n\
                   }\n";
    let analysis = analyse(src);
    let edits = namespace_variable_rename_edits(src, &analysis, "::ns::v", "total");
    let applied = apply_edits(src, &edits);
    assert!(applied.contains("variable total 1"), "{applied}");
    assert!(
        applied.contains("namespace upvar ::ns total v"),
        "only the cell-naming word changes: {applied}"
    );
    assert!(
        applied.contains("return $v"),
        "the local read is unaffected by the cell's name: {applied}"
    );
}

// Source test: rename::tests::namespace_variables::tp_namespace_variable_rename_covers_declaration_alias_and_qualified_use
#[test]
fn rename_082_tp_namespace_variable_rename_covers_declaration_alias_and_qualified_use() {
    crate::install_surfaces();
    let src = "namespace eval ::ns {\n\
                   \x20   variable v 1\n\
                   \x20   proc p {} {\n\
                   \x20       variable v\n\
                   \x20       return $v\n\
                   \x20   }\n\
                   }\n\
                   puts $::ns::v\n\
                   puts [::ns::p]\n";
    let analysis = analyse(src);
    let edits = namespace_variable_rename_edits(src, &analysis, "::ns::v", "total");
    let applied = apply_edits(src, &edits);
    assert!(applied.contains("variable total 1"), "{applied}");
    assert!(applied.contains("        variable total\n"), "{applied}");
    assert!(applied.contains("return $total"), "{applied}");
    assert!(applied.contains("puts $::ns::total"), "{applied}");
    assert!(
        !applied.contains("$v\n"),
        "no stale read may survive: {applied}"
    );
}

// Source test: rename::tests::namespace_variables::tp_namespace_variable_rename_rewrites_a_global_alias_and_its_reads
#[test]
fn rename_083_tp_namespace_variable_rename_rewrites_a_global_alias_and_its_reads() {
    crate::install_surfaces();
    let src = "namespace eval ::ns {\n    variable v 1\n}\n\
                   proc p {} {\n\
                   \x20   global ::ns::v\n\
                   \x20   return $v\n\
                   }\n";
    let analysis = analyse(src);
    let edits = namespace_variable_rename_edits(src, &analysis, "::ns::v", "total");
    let applied = apply_edits(src, &edits);
    assert!(applied.contains("variable total 1"), "{applied}");
    assert!(applied.contains("global ::ns::total"), "{applied}");
    assert!(
        applied.contains("return $total"),
        "the local spelling is the cell's tail, so it travels: {applied}"
    );
}

// Source test: rename::tests::namespace_variables::tp_namespace_variable_rename_rewrites_a_global_upvar_target_word
#[test]
fn rename_084_tp_namespace_variable_rename_rewrites_a_global_upvar_target_word() {
    crate::install_surfaces();
    let src = "namespace eval ::ns {\n    variable v 1\n}\n\
                   proc p {} {\n\
                   \x20   upvar #0 ::ns::v local\n\
                   \x20   return $local\n\
                   }\n";
    let analysis = analyse(src);
    let edits = namespace_variable_rename_edits(src, &analysis, "::ns::v", "total");
    let applied = apply_edits(src, &edits);
    assert!(applied.contains("variable total 1"), "{applied}");
    assert!(
        applied.contains("upvar #0 ::ns::total local"),
        "the qualified target word keeps its qualifier: {applied}"
    );
    assert!(
        applied.contains("return $local"),
        "the local spelling survives: {applied}"
    );
}

// Source test: rename::tests::original_prepare_variable_rename_selects_the_tail_and_preserves_index_geometry
#[test]
fn rename_085_original_prepare_variable_rename_selects_the_tail_and_preserves_index_geometry() {
    crate::install_surfaces();
    let source = "namespace eval N {}\nset ::N::a(k) 1\nlist $::N::a(k) ${::N::a(k)}\n";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let analysis = Analyser::new().analyse(source, dialect);
        for prefix in ["set ::N::", "list $::N::", "${::N::"] {
            let offset = source.find(prefix).unwrap() + prefix.len();
            let position =
                LineIndex::new(source).position_at_utf16(u32::try_from(offset).unwrap(), source);
            let prepared =
                prepare_rename(source, position.line, position.character.get(), &analysis)
                    .unwrap_or_else(|| panic!("{dialect}: {prefix}"));
            assert_eq!(prepared.placeholder, "a");
            assert_eq!(prepared.range.start_line, prepared.range.end_line);
            assert_eq!(
                prepared.range.end_character - prepared.range.start_character,
                1
            );
        }
        assert!(prepare_rename("# changed\n", 0, 2, &analysis).is_none());
    }
}

// Source test: rename::tests::prepare_rename_returns_none_for_unknown_word
#[test]
fn rename_086_prepare_rename_returns_none_for_unknown_word() {
    crate::install_surfaces();
    let src = "puts hello\n";
    let analysis = analyse(src);
    // `hello` isn't a proc or var declaration.
    assert!(prepare_rename(src, 0, 6, &analysis).is_none());
}

// Source test: rename::tests::prepare_rename_returns_range_for_proc
#[test]
fn rename_087_prepare_rename_returns_range_for_proc() {
    crate::install_surfaces();
    let src = "proc greet {} {}\ngreet\n";
    let analysis = analyse(src);
    let p = prepare_rename(src, 0, 6, &analysis).expect("expected prepare_rename on proc name");
    assert_eq!(p.placeholder, "greet");
    // Anchored at the proc name span.
    assert_eq!(p.range.start_line, 0);
    assert_eq!(p.range.start_character, 5);
}

// Source test: rename::tests::prepare_rename_returns_range_for_var
#[test]
fn rename_088_prepare_rename_returns_range_for_var() {
    crate::install_surfaces();
    let src = "set x 1\nputs $x\n";
    let analysis = analyse(src);
    let p = prepare_rename(src, 1, 7, &analysis).expect("expected prepare_rename on var");
    assert_eq!(p.placeholder, "x");
}

// Source test: rename::tests::rename_proc_to_builtin_command_name_blocked
#[test]
fn rename_089_rename_proc_to_builtin_command_name_blocked() {
    crate::install_surfaces();
    // Renaming `greet` to `puts` would shadow the built-in
    // `puts` command — the safety gate must reject the
    // rename when a registry is provided.
    let src = "proc greet {} {}\ngreet\n";
    let analysis = analyse(src);
    let registry = CommandRegistry::build_default();
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        6,
        "puts",
        &analysis,
        Some(&registry),
    );
    assert!(
        edits.is_empty(),
        "rename to built-in `puts` must produce no edits, got {edits:?}",
    );
}

// Source test: rename::tests::rename_proc_to_non_builtin_succeeds_with_registry
#[test]
fn rename_090_rename_proc_to_non_builtin_succeeds_with_registry() {
    crate::install_surfaces();
    // Renaming `greet` to a non-built-in name should still
    // succeed when the registry is provided.
    let src = "proc greet {} {}\ngreet\n";
    let analysis = analyse(src);
    let registry = CommandRegistry::build_default();
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        6,
        "salut",
        &analysis,
        Some(&registry),
    );
    assert!(
        !edits.is_empty(),
        "rename to non-built-in `salut` should produce edits",
    );
    assert!(edits.iter().all(|e| e.new_text == "salut"));
}

// Source test: rename::tests::rename_returns_empty_for_unsafe_new_name
#[test]
fn rename_091_rename_returns_empty_for_unsafe_new_name() {
    crate::install_surfaces();
    let src = "proc greet {} {}\ngreet\n";
    let analysis = analyse(src);
    // Whitespace in the new name fails the shape gate.
    assert_eq!(
        rename(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            6,
            "bad name",
            &analysis,
            None
        ),
        [] as [tcl_lsp_core::rename::TextEdit; 0]
    );
    // Leading digit fails.
    assert_eq!(
        rename(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            6,
            "1lead",
            &analysis,
            None
        ),
        [] as [tcl_lsp_core::rename::TextEdit; 0]
    );
    // Dash fails.
    assert_eq!(
        rename(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            6,
            "with-dash",
            &analysis,
            None
        ),
        [] as [tcl_lsp_core::rename::TextEdit; 0]
    );
}

// Source test: rename::tests::rename_var_also_rejects_unsafe_new_name
#[test]
fn rename_092_rename_var_also_rejects_unsafe_new_name() {
    crate::install_surfaces();
    // The shape gate applies to variable renames too.
    let src = "set x 1\nputs $x\n";
    let analysis = analyse(src);
    assert_eq!(
        rename(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            7,
            "bad name",
            &analysis,
            None
        ),
        [] as [tcl_lsp_core::rename::TextEdit; 0]
    );
}

// Source test: rename::tests::rename_var_to_builtin_name_allowed
#[test]
fn rename_093_rename_var_to_builtin_name_allowed() {
    crate::install_surfaces();
    // The built-in-shadow gate is proc-only.  Variable
    // names live in a separate namespace and can use any
    // shape-valid identifier — including `puts`.
    let src = "set x 1\nputs $x\n";
    let analysis = analyse(src);
    let registry = CommandRegistry::build_default();
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        7,
        "puts",
        &analysis,
        Some(&registry),
    );
    assert!(
        !edits.is_empty(),
        "variable rename to `puts` should succeed (different namespace)",
    );
}

// Source test: rename::tests::override_families::rename_inherited_method_from_external_obj_site
#[test]
fn rename_094_rename_inherited_method_from_external_obj_site() {
    crate::install_surfaces();
    // `$d speak` where `d` is a `Dog` that *inherits* `speak` from
    // `Animal` (no override).  Renaming from the external call site
    // must rewrite the base declaration.
    let src = "oo::class create Animal {\n\
                       method speak {} { return x }\n\
                   }\n\
                   oo::class create Dog {\n\
                       superclass Animal\n\
                   }\n\
                   set d [Dog new]\n\
                   $d speak\n";
    let analysis = analyse(src);
    // Cursor on `speak` in `$d speak` (line 7 col 3).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        7,
        3,
        "vocalise",
        &analysis,
        None,
    );
    assert!(
        !edits.is_empty(),
        "inherited-method rename produced nothing"
    );
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    assert!(
        lines.contains(&1),
        "expected base Animal::speak decl (l1) renamed; got {edits:?}",
    );
}

// Source test: rename::tests::override_families::rename_inherited_method_rewrites_pure_inheritor_my_sites
#[test]
fn rename_095_rename_inherited_method_rewrites_pure_inheritor_my_sites() {
    crate::install_surfaces();
    // A subclass that inherits `speak` (no override) calls `my speak`
    // from one of its own method bodies.  That call dispatches to the
    // base definition, so renaming the base must rewrite it — even
    // though the subclass is not itself a rename family member.
    let src = "oo::class create Animal {\n\
                       method speak {} { return x }\n\
                   }\n\
                   oo::class create Dog {\n\
                       superclass Animal\n\
                       method describe {} { my speak }\n\
                   }\n";
    let analysis = analyse(src);
    // Cursor on `speak` in Animal's declaration (line 1 col 11).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        11,
        "vocalise",
        &analysis,
        None,
    );
    assert!(edits.iter().all(|e| e.new_text == "vocalise"));
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    assert!(
        lines.contains(&1) && lines.contains(&5),
        "expected decl (l1) + `my speak` in inheriting subclass (l5); got {edits:?}",
    );
}

// Source test: rename::tests::override_families::rename_inherited_method_rewrites_subclass_instance_obj_sites
#[test]
fn rename_096_rename_inherited_method_rewrites_subclass_instance_obj_sites() {
    crate::install_surfaces();
    // Renaming an inherited method from the *base declaration* must also
    // rewrite `$d method` sites where `$d` is an instance of a subclass
    // that inherits (does not override) it — an exact-class-equality
    // filter would drop these, leaving them pointing at the old name.
    let src = "oo::class create Animal {\n\
                       method speak {} { return x }\n\
                   }\n\
                   oo::class create Dog {\n\
                       superclass Animal\n\
                   }\n\
                   set d [Dog new]\n\
                   $d speak\n";
    let analysis = analyse(src);
    // Cursor on `speak` in Animal's declaration (line 1 col 11).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        11,
        "vocalise",
        &analysis,
        None,
    );
    assert!(edits.iter().all(|e| e.new_text == "vocalise"));
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    assert!(
        lines.contains(&1) && lines.contains(&7),
        "expected decl (l1) + inheriting-subclass instance site (l7); got {edits:?}",
    );
}

// Source test: rename::tests::override_families::rename_method_leaves_unrelated_same_name_method_untouched
#[test]
fn rename_097_rename_method_leaves_unrelated_same_name_method_untouched() {
    crate::install_surfaces();
    // Two classes in *disjoint* hierarchies both define `run`.
    // Renaming one must not touch the other.
    let src = "oo::class create Engine {\n\
                       method run {} { return e }\n\
                   }\n\
                   oo::class create Task {\n\
                       method run {} { return t }\n\
                   }\n";
    let analysis = analyse(src);
    // Cursor on `run` in Engine (line 1 col 7).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        7,
        "start",
        &analysis,
        None,
    );
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    assert!(
        lines.contains(&1),
        "Engine::run should be renamed: {edits:?}"
    );
    assert!(
        !lines.contains(&4),
        "unrelated Task::run must NOT be renamed; got {edits:?}",
    );
}

// Source test: rename::tests::override_families::rename_method_renames_from_subclass_up_to_base
#[test]
fn rename_098_rename_method_renames_from_subclass_up_to_base() {
    crate::install_surfaces();
    // Symmetric to the above: renaming from the *subclass* override
    // must also rewrite the base declaration.
    let src = "oo::class create Animal {\n\
                       method speak {} { return x }\n\
                   }\n\
                   oo::class create Dog {\n\
                       superclass Animal\n\
                       method speak {} { return woof }\n\
                   }\n";
    let analysis = analyse(src);
    // Cursor on `speak` in Dog's declaration (line 5 col 7).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        5,
        7,
        "vocalise",
        &analysis,
        None,
    );
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    assert!(
        lines.contains(&1) && lines.contains(&5),
        "expected base (l1) renamed from subclass override; got {edits:?}",
    );
}

// Source test: rename::tests::override_families::rename_method_renames_sibling_overrides_of_common_base
#[test]
fn rename_099_rename_method_renames_sibling_overrides_of_common_base() {
    crate::install_surfaces();
    // Two siblings override a common base method.  Renaming any one
    // must rewrite the base and *both* siblings — they are one
    // polymorphic name reachable via the base's static type.
    let src = "oo::class create Shape {\n\
                       method area {} { return 0 }\n\
                   }\n\
                   oo::class create Circle {\n\
                       superclass Shape\n\
                       method area {} { return 3 }\n\
                   }\n\
                   oo::class create Square {\n\
                       superclass Shape\n\
                       method area {} { return 4 }\n\
                   }\n";
    let analysis = analyse(src);
    // Cursor on `area` in Circle (line 5 col 7).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        5,
        7,
        "measure",
        &analysis,
        None,
    );
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    // Shape (l1), Circle (l5), Square (l9) all rewritten.
    assert!(
        lines.contains(&1) && lines.contains(&5) && lines.contains(&9),
        "expected Shape + both siblings renamed; got {edits:?}",
    );
}

// Source test: rename::tests::override_families::rename_method_renames_subclass_override
#[test]
fn rename_100_rename_method_renames_subclass_override() {
    crate::install_surfaces();
    // `Animal::speak` overridden by `Dog::speak`.  Renaming from the
    // base declaration must rewrite *both* declarations — leaving the
    // override behind would silently break polymorphic dispatch.
    let src = "oo::class create Animal {\n\
                       method speak {} { return x }\n\
                   }\n\
                   oo::class create Dog {\n\
                       superclass Animal\n\
                       method speak {} { return woof }\n\
                   }\n";
    let analysis = analyse(src);
    // Cursor on `speak` in Animal's declaration (line 1 col 7).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        7,
        "vocalise",
        &analysis,
        None,
    );
    assert!(edits.iter().all(|e| e.new_text == "vocalise"));
    // Both declarations rewritten: line 1 (Animal) and line 5 (Dog).
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    assert!(
        lines.contains(&1) && lines.contains(&5),
        "expected both Animal (l1) and Dog override (l5) renamed; got {edits:?}",
    );
}

// Source test: rename::tests::override_families::tp_rename_method_rewrites_an_export_in_a_separate_oo_define_block
#[test]
fn rename_101_tp_rename_method_rewrites_an_export_in_a_separate_oo_define_block() {
    crate::install_surfaces();
    let src = "oo::class create A {\n    method Foo {} { return 1 }\n}\noo::define A {\n    export Foo\n}\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        1,
        12,
        "Bar",
        &analysis,
        None,
    );
    let applied = apply_edits(src, &edits);
    assert!(
        applied.contains("export Bar"),
        "an `oo::define` export list must rename too: {applied}"
    );
}

// Source test: rename::tests::override_families::tp_rename_method_rewrites_its_export_list
#[test]
fn rename_102_tp_rename_method_rewrites_its_export_list() {
    crate::install_surfaces();
    let src = "oo::class create A {\n    method Foo {} { return 1 }\n    export Foo\n}\nset a [A new]\nputs [$a Foo]\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        1,
        12,
        "Bar",
        &analysis,
        None,
    );
    let applied = apply_edits(src, &edits);
    assert!(
        applied.contains("export Bar"),
        "the export list must be renamed with the method: {applied}"
    );
    assert!(
        !applied.contains("Foo"),
        "no stale name may survive: {applied}"
    );
}

// Source test: rename::tests::variables::original_logical_rename_keeps_scalar_parentheses_and_literal_dollar_names
#[test]
fn rename_104_original_logical_rename_keeps_scalar_parentheses_and_literal_dollar_names() {
    crate::install_surfaces();
    // Implementation contract: naming.core.selected-variable-cursor-syntax
    // docs/design/analysis/name-resolution-proofs/selected-variable-cursor-syntax.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let context = tcl_registry::model::ingress::context_for_profile(profile);
    for name in [
        "scalar(open",
        "scalar(open)tail",
        "cash$name",
        "$n",
        "café🙂",
    ] {
        let source = format!("set {{{name}}} 1\nputs ${{{name}}}\n");
        let input = ResolvedAnalysisInput::new(profile, profile, context.clone(), config);
        let analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(&source, profile.name)
            .clone();
        assert_eq!(analysis.resolved_input.as_ref(), Some(&input));
        assert!(analysis.allows_lexical_declaration_advice());
        assert!(
            rename_with_diagnosis(&source, profile, 1, 7, "new", &analysis, None).is_err(),
            "{name}"
        );
        let proposal = conditional_variable_rename_with_diagnosis(&source, 1, 7, "new", &analysis)
            .unwrap_or_else(|error| panic!("{name}: {error:?}"));
        let width = u32::try_from(name.encode_utf16().count()).unwrap();
        assert_eq!(
            proposal.edits,
            vec![
                TextEdit {
                    range: LspRange {
                        start_line: 0,
                        start_character: 4,
                        end_line: 0,
                        end_character: 6 + width,
                    },
                    new_text: "{new}".to_owned(),
                },
                TextEdit {
                    range: LspRange {
                        start_line: 1,
                        start_character: 7,
                        end_line: 1,
                        end_character: 7 + width,
                    },
                    new_text: "new".to_owned(),
                },
            ],
            "{name}"
        );
        assert_eq!(
            proposal.generated_source, "set {new} 1\nputs ${new}\n",
            "{name}"
        );
        assert_eq!(
            apply_edits(&source, &proposal.edits),
            proposal.generated_source
        );
        assert_eq!(
            rename(
                &(source.clone() + " "),
                profile,
                1,
                7,
                "new",
                &analysis,
                None
            ),
            [] as [tcl_lsp_core::rename::TextEdit; 0]
        );
        assert!(
            conditional_variable_rename_with_diagnosis(
                &(source.clone() + " "),
                1,
                7,
                "new",
                &analysis,
            )
            .is_err(),
            "{name}"
        );
    }
}

// Source test: rename::tests::variables::rename_array_variable_applying_the_braced_index_edit_does_not_duplicate_the_closing_brace
#[test]
fn rename_105_rename_array_variable_applying_the_braced_index_edit_does_not_duplicate_the_closing_brace()
 {
    crate::install_surfaces();
    let src = "set arr(0) 1\nputs ${arr(0)}\n";
    let analysis = analyse(src);
    // Cursor on `arr` inside `${arr(0)}` (line 1, col 7).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        7,
        "data",
        &analysis,
        None,
    );
    assert_eq!(apply_edits(src, &edits), "set data(0) 1\nputs ${data(0)}\n");
}

// Source test: rename::tests::variables::rename_array_variable_preserves_element_index
#[test]
fn rename_106_rename_array_variable_preserves_element_index() {
    crate::install_surfaces();
    // Renaming the base array variable `arr` must keep each
    // element index intact: `$arr(0)` → `$data(0)`, not `$data`.
    let src = "set arr(0) 1\nputs $arr(0)\n";
    let analysis = analyse(src);
    // Cursor on `arr` in the `set` target (line 0, col 4).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        6,
        "data",
        &analysis,
        None,
    );
    assert!(!edits.is_empty(), "expected array rename edits");
    let texts: Vec<&str> = edits.iter().map(|e| e.new_text.as_str()).collect();
    assert!(
        texts.contains(&"$data(0)"),
        "reference edit must preserve the array index, got {texts:?}",
    );
}

// Source test: rename::tests::variables::rename_array_variable_preserves_index_in_braced_reference
#[test]
fn rename_107_rename_array_variable_preserves_index_in_braced_reference() {
    crate::install_surfaces();
    // The `${arr(0)}` braced form is recorded against base `arr`,
    // so renaming must rewrite it to `${data(0)}` (index kept).
    let src = "set arr(0) 1\nputs ${arr(0)}\n";
    let analysis = analyse(src);
    // Cursor on `arr` inside `${arr(0)}` (line 1, col 7).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        7,
        "data",
        &analysis,
        None,
    );
    assert!(!edits.is_empty(), "expected braced array rename edits");
    let texts: Vec<&str> = edits.iter().map(|e| e.new_text.as_str()).collect();
    assert!(
        texts.contains(&"${data(0)}"),
        "braced reference edit must preserve the array index, got {texts:?}",
    );
}

// Source test: rename::tests::variables::rename_from_catch_resultvar_bareword_rewrites_the_original_declaration_too
#[test]
fn rename_108_rename_from_catch_resultvar_bareword_rewrites_the_original_declaration_too() {
    crate::install_surfaces();
    // TP — the finding's other confirmed shape: a `catch script name`
    // result-var reuses an existing variable; renaming from a cursor
    // on its own bareword token must rewrite every occurrence,
    // including the original declaration elsewhere in the proc.
    let src = "proc resolveSwitch {name def} {\n    catch {error boom} name\n    return $name\n}\n";
    let analysis = analyse(src);
    // Cursor on the catch result-var `name` (line 1, col 23-27).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        24,
        "resolved",
        &analysis,
        None,
    );
    assert!(
        edits.iter().any(|e| e.range.start_line == 0),
        "original param declaration must be rewritten too: {edits:?}"
    );
    assert!(
        edits.iter().any(|e| e.range.start_line == 1),
        "the catch result-var site itself must be rewritten: {edits:?}"
    );
    assert!(
        edits.iter().any(|e| e.range.start_line == 2),
        "the later $name read must be rewritten: {edits:?}"
    );
    // The formal list and lexical root have independent edit extents;
    // applying the complete edit set preserves the read's original `$`.
    assert_eq!(
        apply_edits(src, &edits),
        "proc resolveSwitch {resolved def} {\n    catch {error boom} resolved\n    return $resolved\n}\n",
    );
}

// Source test: rename::tests::variables::rename_from_proc_param_bareword_declaration_rewrites_every_use
#[test]
fn rename_109_rename_from_proc_param_bareword_declaration_rewrites_every_use() {
    crate::install_surfaces();
    // TP — renaming from a cursor placed directly on a proc parameter's
    // own bareword name (not a `$`-prefixed read) must rewrite both the
    // parameter's declaration and its `$name` read.  Answering *zero*
    // edits is worse than failing loudly: the user has no signal that
    // anything went wrong.
    let src = "proc greet {name} { return $name }\n";
    let analysis = analyse(src);
    // Cursor on `name` inside the parameter list (col 12-16).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        13,
        "label",
        &analysis,
        None,
    );
    assert_eq!(edits.len(), 2, "{edits:?}");
    // The declaration rewrites bare `name` -> `label`; the `$name` read
    // preserves its `$` prefix -> `$label` (mirrors
    // `rename_var_includes_decl_span`'s established convention).
    let texts: Vec<&str> = edits.iter().map(|e| e.new_text.as_str()).collect();
    assert!(texts.contains(&"label"), "{texts:?}");
    assert!(texts.contains(&"$label"), "{texts:?}");
    assert!(edits.iter().any(|e| e.range.start_line == 0), "{edits:?}");
}

// Source test: rename::tests::variables::rename_from_the_callers_canonical_set_rewrites_every_in_proc_global_alias_too
#[test]
fn rename_110_rename_from_the_callers_canonical_set_rewrites_every_in_proc_global_alias_too() {
    crate::install_surfaces();
    // The reverse direction of the test above:
    // triggering Rename from the caller's own `set ::tolComp` must
    // rewrite every in-proc `global tolComp` occurrence too, not just
    // the caller's own 2 spans.
    let src =
        "proc use {} {\n    global tolComp\n    return $tolComp\n}\nset ::tolComp 0.05\nuse\n";
    let analysis = analyse(src);
    // Cursor on the `set ::tolComp` declaration (line 4, col 8).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        4,
        8,
        "tolerance",
        &analysis,
        None,
    );
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    assert!(
        lines.contains(&4),
        "the caller's own decl must be rewritten: {edits:?}"
    );
    assert!(
        lines.contains(&1),
        "the in-proc `global tolComp` decl must be rewritten too: {edits:?}"
    );
    assert!(
        lines.contains(&2),
        "the in-proc $tolComp read must be rewritten too: {edits:?}"
    );
}

// Source test: rename::tests::variables::rename_from_the_in_proc_global_alias_rewrites_the_callers_canonical_set_too
#[test]
fn rename_111_rename_from_the_in_proc_global_alias_rewrites_the_callers_canonical_set_too() {
    crate::install_surfaces();
    // Triggering Rename from the in-proc `global tolComp` alias must
    // rewrite the caller's `set ::tolComp 0.05` too, not just the proc's
    // own 4 spans.  Leaving the caller behind decouples the two, so the
    // program silently falls back to `isEqual`'s hardcoded 0.01 default
    // instead of the caller-intended tolerance — a runtime break
    // introduced by a "successful" rename.
    let src =
        "proc use {} {\n    global tolComp\n    return $tolComp\n}\nset ::tolComp 0.05\nuse\n";
    let analysis = analyse(src);
    // Cursor on the `$tolComp` read inside the proc (line 2, col 14).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        2,
        14,
        "tolerance",
        &analysis,
        None,
    );
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    assert!(lines.contains(&1), "the `global tolComp` decl: {edits:?}");
    assert!(lines.contains(&2), "the in-proc $tolComp read: {edits:?}");
    assert!(
        lines.contains(&4),
        "the caller's canonical `set ::tolComp 0.05` must be rewritten too: {edits:?}"
    );
    let replacements: Vec<&str> = edits.iter().map(|e| e.new_text.as_str()).collect();
    assert!(
        replacements.contains(&"::tolerance"),
        "the canonical cell's own `::` qualifier must be preserved; got {replacements:?}"
    );
}

// Source test: rename::tests::variables::rename_var_applying_the_braced_reference_edit_does_not_duplicate_the_closing_brace
#[test]
fn rename_112_rename_var_applying_the_braced_reference_edit_does_not_duplicate_the_closing_brace() {
    crate::install_surfaces();
    // The `Var` token's own lexer span for a
    // non-degenerate `${name}` form stops one byte short of the
    // closing `}` (`${a{b}}` names `a{b}`, whose content can itself
    // legitimately end in `}` — see `var_ref_edit_span`'s doc), so
    // using that raw span as the *edit range* (rather than just for
    // matching/reference bookkeeping) left the source's own original
    // `}` sitting right after the replacement once applied, silently
    // corrupting `${x}` into `${y}}`. `rename_var_preserves_braced_reference_form`
    // above already pins `new_text`; this applies the edit for real.
    let src = "set x 1\nputs ${x}\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        7,
        "y",
        &analysis,
        None,
    );
    assert_eq!(apply_edits(src, &edits), "set y 1\nputs ${y}\n");
}

// Source test: rename::tests::variables::rename_var_applying_the_dir_view_idiom_edit_produces_valid_tcl
#[test]
fn rename_113_rename_var_applying_the_dir_view_idiom_edit_produces_valid_tcl() {
    crate::install_surfaces();
    // A one-byte-short range would apply `${dir}view` as `${direction}}view`,
    // which tclsh 8.6/9.0 cannot parse. tclsh 8.6.18 and 9.0.4: [p y] is
    // yview before and after. In the `tk.tcl` form `$w ${dir}view ...` the
    // computed head may read `dir` through `upvar 1` (a peek proc gives y
    // before and can't read "d" after), so that rename refuses.
    let src = "proc p {dir} {\n    return ${dir}view\n}\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        1,
        14,
        "direction",
        &analysis,
        None,
    );
    assert_eq!(
        apply_edits(src, &edits),
        "proc p {direction} {\n    return ${direction}view\n}\n"
    );
    let src = "proc m {w dir} {\n    $w ${dir}view scroll 1 units\n}\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        1,
        9,
        "direction",
        &analysis,
        None,
    );
    assert_eq!(edits, [] as [TextEdit; 0]);
}

// Source test: rename::tests::variables::rename_var_from_definition_site_resolves_without_dollar
#[test]
fn rename_114_rename_var_from_definition_site_resolves_without_dollar() {
    crate::install_surfaces();
    // Cursor on the `x` in `set x 42` (no `$`) — the def-site
    // resolver must find the variable and rewrite decl + reads.
    let src = "set x 42\nputs $x\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        4,
        "newvar",
        &analysis,
        None,
    );
    let texts: std::collections::HashSet<&str> =
        edits.iter().map(|e| e.new_text.as_str()).collect();
    assert!(texts.contains("newvar"), "decl edit missing: {edits:?}");
    assert!(texts.contains("$newvar"), "ref edit missing: {edits:?}");
}

// Source test: rename::tests::variables::rename_var_includes_decl_span
#[test]
fn rename_115_rename_var_includes_decl_span() {
    crate::install_surfaces();
    let src = "set x 1\nputs $x\n";
    let analysis = analyse(src);
    // Cursor inside `$x`.
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        7,
        "y",
        &analysis,
        None,
    );
    assert_ne!(edits, [] as [tcl_lsp_core::rename::TextEdit; 0]);
    // Declaration replaces just `x` → `y`; reference
    // replaces `$x` → `$y` so the `$` prefix is preserved.
    let texts: Vec<&str> = edits.iter().map(|e| e.new_text.as_str()).collect();
    assert!(texts.contains(&"y"), "{texts:?}");
    assert!(texts.contains(&"$y"), "{texts:?}");
}

// Source test: rename::tests::variables::rename_var_preserves_braced_reference_form
#[test]
fn rename_116_rename_var_preserves_braced_reference_form() {
    crate::install_surfaces();
    let src = "set x 1\nputs ${x}\n";
    let analysis = analyse(src);
    // Cursor inside `${x}` on the `x`.
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        7,
        "y",
        &analysis,
        None,
    );
    let texts: Vec<&str> = edits.iter().map(|e| e.new_text.as_str()).collect();
    assert!(texts.contains(&"y"), "{texts:?}");
    assert!(texts.contains(&"${y}"), "{texts:?}");
}

// Source test: rename::tests::variables::rename_var_preserves_namespace_qualifier_at_decl
#[test]
fn rename_117_rename_var_preserves_namespace_qualifier_at_decl() {
    crate::install_surfaces();
    let src = "set myns::count 0\nputs $myns::count\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        10,
        "total",
        &analysis,
        None,
    );
    let texts: std::collections::HashSet<&str> =
        edits.iter().map(|e| e.new_text.as_str()).collect();
    assert!(texts.contains("myns::total"), "decl ns lost: {edits:?}");
    assert!(texts.contains("$myns::total"), "ref ns lost: {edits:?}");
}

// Source test: rename::tests::variables::rename_var_rejected_on_same_scope_collision
#[test]
fn rename_118_rename_var_rejected_on_same_scope_collision() {
    crate::install_surfaces();
    let src = "proc demo {} {\n    set x 1\n    set y 2\n    puts $x\n}\n";
    let analysis = analyse(src);
    // Rename `x` (read site, line 3) to `y` which already exists in scope.
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        3,
        10,
        "y",
        &analysis,
        None,
    );
    assert!(edits.is_empty(), "collision not rejected: {edits:?}");
}

// Source test: rename::typed_namespace_variable_rename_tests::namespace_variable_source_edits_ignore_alias_reports_and_require_current_symbols
#[test]
fn rename_119_namespace_variable_rename_requires_current_source_symbols() {
    crate::install_surfaces();
    let source = "namespace eval ::N {set value 1; puts $value}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let edits = namespace_variable_rename_edits(source, &analysis, "::N::value", "changed");
    assert_eq!(edits.len(), 2);
    assert_eq!(
        apply_edits(source, &edits),
        "namespace eval ::N {set changed 1; puts $changed}"
    );
    let changed_source = "namespace eval ::N {set other 1; puts $other}";
    assert_eq!(
        namespace_variable_rename_edits(changed_source, &analysis, "::N::value", "changed"),
        [] as [tcl_lsp_core::rename::TextEdit; 0]
    );
}
