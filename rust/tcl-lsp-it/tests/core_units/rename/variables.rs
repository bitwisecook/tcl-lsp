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
            rename_with_diagnosis(
                &source,
                profile,
                1,
                7,
                "new",
                crate::rename_host::rename_analysis(&analysis),
                None
            )
            .is_err(),
            "{name}"
        );
        let proposal = conditional_variable_rename_with_diagnosis(
            &source,
            1,
            7,
            "new",
            crate::rename_host::rename_analysis(&analysis),
        )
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
                crate::rename_host::rename_analysis(&analysis),
                None
            ),
            [] as [tcl_ide_edit::rename::TextEdit; 0]
        );
        assert!(
            conditional_variable_rename_with_diagnosis(
                &(source.clone() + " "),
                1,
                7,
                "new",
                crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
    // yview before and after.
    let src = "proc p {dir} {\n    return ${dir}view\n}\n";
    let analysis = analyse(src);
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        1,
        14,
        "direction",
        crate::rename_host::rename_analysis(&analysis),
        None,
    );
    assert_eq!(
        apply_edits(src, &edits),
        "proc p {direction} {\n    return ${direction}view\n}\n"
    );
    // The `tk.tcl` form, whose head is computed. The command it runs may read
    // `dir` through `upvar 1` (a peek proc gives y before and can't read "d"
    // after), so the rename refuses where a procedure of the program does.
    let src = "proc m {w dir} {\n    $w ${dir}view scroll 1 units\n}\n";
    let peek = format!("{src}proc peek args {{\n    upvar 1 dir d\n    return $d\n}}\n");
    for (src, expected) in [
        (
            src,
            "proc m {w direction} {\n    $w ${direction}view scroll 1 units\n}\n",
        ),
        (&peek, &peek),
    ] {
        let analysis = analyse(src);
        let edits = rename(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            1,
            9,
            "direction",
            crate::rename_host::rename_analysis(&analysis),
            None,
        );
        assert_eq!(apply_edits(src, &edits), expected);
    }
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
        None,
    );
    assert_ne!(edits, [] as [tcl_ide_edit::rename::TextEdit; 0]);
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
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
        crate::rename_host::rename_analysis(&analysis),
        None,
    );
    assert!(edits.is_empty(), "collision not rejected: {edits:?}");
}

/// Renaming a braced name replaces the name between its delimiters, so
/// `set {renamed} first` keeps its braces; tclsh 8.4–9.1 print `firstsecond`
/// before and after. A new name that would end the braced word gets no edit
/// (#2671).
#[test]
fn rename_braced_variable_declaration_keeps_its_delimiters_2671() {
    crate::install_surfaces();
    for name in ["変数", "longname"] {
        let source = format!(
            "proc p {{}} {{\n set {{{name}}} first\n append {{{name}}} second\n puts ${{{name}}}\n}}\np\n"
        );
        let edits = rename_at_8_6(&source, 3, 8, "renamed").expect(name);
        assert_eq!(
            apply_edits(&source, &edits),
            "proc p {} {\n set {renamed} first\n append {renamed} second\n puts ${renamed}\n}\np\n",
            "{name}"
        );
        let refused = rename_at_8_6(&source, 3, 8, "a}b");
        assert!(
            refused.as_ref().is_ok_and(Vec::is_empty) || refused.is_err(),
            "{name}: {refused:?}"
        );
    }
}
