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

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_edit::namespace_rename::{namespace_rename_edits, namespace_segment_at};
use tcl_ide_model::positions::LspRange;
use tcl_lexer::{LineIndex, Span, Utf16Col};
use tcl_syntax::naming::{
    AuthoredNamespaceComponent as WrittenCellOccurrence,
    AuthoredNamespaceOccurrencePurpose as WrittenNamePurpose,
    authored_namespace_component_extent as written_cell_occurrence,
};

fn analyse(source: &str) -> AnalysisResult {
    tcl_irules::analyser().analyse(source, "tcl8.6").clone()
}

fn offset_at(index: &LineIndex, source: &str, line: u32, character: u32) -> usize {
    index.offset_at_utf16(line, Utf16Col::new(character), source) as usize
}

fn apply_edits(source: &str, edits: &[tcl_ide_edit::rename::TextEdit]) -> String {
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

fn symbol(source: &str, analysis: &AnalysisResult, written: &str) -> String {
    let cursor = u32::try_from(source.find(written).expect("selected namespace spelling")).unwrap();
    tcl_ide_names::namespace_symbol::namespace_cell_at_offset(source, analysis, cursor)
        .expect("public namespace selection")
}

fn apply(
    source: &str,
    analysis: &AnalysisResult,
    cell: &str,
    new_tail: &str,
) -> Result<String, tcl_core_types::Refusal<LspRange>> {
    let profile = analysis
        .resolved_profile()
        .unwrap_or_else(tcl_dialect::DialectProfile::plain_tcl);
    let edits = namespace_rename_edits(source, profile, analysis, cell, new_tail)?;
    Ok(apply_edits(source, &edits))
}

fn renamed(source: &str, cell: &str, new_tail: &str) -> Result<String, String> {
    let analysis = analyse(source);
    apply(source, &analysis, cell, new_tail).map_err(|refusal| refusal.reason)
}

// Source test: namespace_rename::original::namespace_tail_purpose_tests::original_namespace_rename_keeps_equal_global_command_and_variable_tails
#[test]
fn namespace_rename_00_original_namespace_rename_keeps_equal_global_command_and_variable_tails() {
    crate::install_surfaces();
    let source = "namespace eval ::old {}; proc ::old {} {}; set ::old 1; list $::old";
    let analysis = analyse(source);
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let edits = namespace_rename_edits(source, profile, &analysis, "::old", "new").unwrap();
    assert_eq!(edits.len(), 1);
    assert_eq!(
        apply_edits(source, &edits),
        "namespace eval ::new {}; proc ::old {} {}; set ::old 1; list $::old"
    );
    for environment in ["tcl9.1", "f5-irules"] {
        let foreign =
            tcl_registry::model::ingress::resolve_environment(environment).analyser_profile();
        assert!(namespace_rename_edits(source, foreign, &analysis, "::old", "new").is_err());
    }
}

// Source test: namespace_rename::original::tests::original_namespace_coverage_reuses_analysis_body_sources_and_rejects_foreign_images
#[test]
fn namespace_rename_01_original_namespace_coverage_reuses_analysis_body_sources_and_rejects_foreign_images()
 {
    crate::install_surfaces();
    let source = "namespace eval ::old {}; proc p {} {if {1} {list [namespace exists ::old]}}";
    let analysis = analyse(source);
    let profile = analysis.resolved_profile().unwrap();
    let edits = namespace_rename_edits(source, profile, &analysis, "::old", "new").unwrap();
    assert!(apply_edits(source, &edits).contains("namespace exists ::new"));
    let changed = source.replace("::old", "::new");
    assert!(namespace_rename_edits(&changed, profile, &analysis, "::old", "new").is_err());
}

// Source test: namespace_rename::original::tests::original_namespace_rename_batches_path_children_and_preserves_other_native_values
#[test]
fn namespace_rename_02_original_namespace_rename_batches_path_children_and_preserves_other_native_values()
 {
    crate::install_surfaces();
    let source = r"namespace eval ::old {}; namespace eval ::old::inner {}; namespace path {::old ::other\uD800 ::old::inner}";
    let analysis = analyse(source);
    let selected = symbol(source, &analysis, "::old");
    let after = apply(source, &analysis, &selected, "new").unwrap();
    let result = analyse(&after);
    let path = result
        .namespace_refs
        .iter()
        .filter_map(|row| row.original_name_input.as_ref())
        .filter(|input| {
            input
                .original_static_list_container()
                .is_some_and(|container| !container.ordinals().is_empty())
        })
        .map(|input| input.bytes().to_vec())
        .collect::<Vec<_>>();
    assert_eq!(
        path,
        [
            b"::new".to_vec(),
            b"::other\xed\xa0\x80".to_vec(),
            b"::new::inner".to_vec()
        ]
    );
}

// Source test: namespace_rename::original::tests::original_namespace_rename_coverage_detects_escaped_names_in_unpositioned_data
#[test]
fn namespace_rename_03_original_namespace_rename_coverage_detects_escaped_names_in_unpositioned_data()
 {
    crate::install_surfaces();
    let source = r"namespace eval ::old {}; set dispatch {\u003A\u003Aold::tick}; set script {list ${::old::v}}";
    let analysis = analyse(source);
    let selected = symbol(source, &analysis, "::old");
    assert!(apply(source, &analysis, &selected, "new").is_err());
}

// Source test: namespace_rename::original::tests::original_namespace_rename_preserves_braced_and_array_variable_boundaries
#[test]
fn namespace_rename_05_original_namespace_rename_preserves_braced_and_array_variable_boundaries() {
    crate::install_surfaces();
    let source =
        "namespace eval ::old {}; set ::old::v 1; set ::old::a(k) 2; list ${::old::v} $::old::a(k)";
    let analysis = analyse(source);
    let selected = symbol(source, &analysis, "::old");
    let after = apply(source, &analysis, &selected, "new").unwrap();
    assert!(after.contains("${::new::v}"));
    assert!(after.contains("$::new::a(k)"));
}

// Source test: namespace_rename::original::tests::original_namespace_rename_refuses_readonly_computed_and_stale_sources
#[test]
fn namespace_rename_06_original_namespace_rename_refuses_readonly_computed_and_stale_sources() {
    crate::install_surfaces();
    let source = "namespace eval ::old {}; set ns ::old; namespace exists $ns";
    let analysis = analyse(source);
    let selected = symbol(source, &analysis, "::old");
    assert!(apply(source, &analysis, &selected, "new").is_err());
    assert!(
        apply(
            &source.replace("::old", "::other"),
            &analysis,
            &selected,
            "new"
        )
        .is_err()
    );
}

// Source test: namespace_rename::original::tests::original_namespace_rename_unknown_operands_refuse_only_unruled_out_prefixes
#[test]
fn namespace_rename_07_original_namespace_rename_unknown_operands_refuse_only_unruled_out_prefixes()
{
    crate::install_surfaces();
    for (operand, refuses) in [("$ns", true), ("::old::$ns", true), ("::other::$ns", false)] {
        let source =
            format!("namespace eval ::old {{}}; proc mk {{ns}} {{namespace eval {operand} {{}}}}");
        let analysis = analyse(&source);
        let selected = symbol(&source, &analysis, "::old");
        let result = apply(&source, &analysis, &selected, "new");
        assert_eq!(result.is_err(), refuses, "{operand}: {result:?}");
        if refuses {
            assert!(result.unwrap_err().reason.contains("computed at run time"));
        }
    }
}

// Source test: namespace_rename::potential_source_coverage_tests::namespace_hazard_negative_requires_complete_original_source_coverage
#[test]
fn namespace_rename_08_namespace_hazard_negative_requires_complete_original_source_coverage() {
    crate::install_surfaces();
    for body in ["set value 1", "if {1} {set value 2}"] {
        let source = format!("namespace eval ::kept {{}}; {body}");
        let analysis = analyse(&source);
        assert!(
            namespace_rename_edits(
                &source,
                analysis.resolved_profile().unwrap(),
                &analysis,
                "::kept",
                "new"
            )
            .is_ok(),
            "{body}"
        );
    }
    for body in [
        "set value 1; $handler {}",
        "set value 1; if {1} $body",
        "set value 1; apply $lambda",
    ] {
        let source = format!("namespace eval ::kept {{}}; {body}");
        let analysis = analyse(&source);
        let refusal = namespace_rename_edits(
            &source,
            analysis.resolved_profile().unwrap(),
            &analysis,
            "::kept",
            "new",
        )
        .expect_err("an unrepresented source body cannot establish hazard-free coverage");
        assert!(
            refusal
                .reason
                .contains("potential source coverage is unavailable"),
            "{body}: {}",
            refusal.reason
        );
    }
}

// Source test: namespace_rename::tests::logical_braced_variable_geometry_uses_the_actual_header_span_and_close_rule
#[test]
fn namespace_rename_09_logical_braced_variable_geometry_uses_the_actual_header_span_and_close_rule()
{
    crate::install_surfaces();
    // naming.editor.logical-written-component-geometry
    // docs/design/analysis/name-resolution-proofs/logical-written-component-geometry.md
    // Actual produced source span; no Native cell or edit admission.
    let source = "namespace eval {::app::old(x)} {}\nset {::app::old(x)::v} 1\nputs ${::::app:::old(x)::v}\n";
    let analysis = tcl_irules::analyser().analyse(source, "tcl");
    assert!(analysis.allows_lexical_declaration_advice());
    let row = analysis
        .qualified_var_refs
        .iter()
        .find(|row| {
            source
                .get(row.span.as_range())
                .is_some_and(|raw| raw.starts_with("${"))
        })
        .expect("actual braced variable occurrence");
    let config = tcl_lexer::LexerConfig::from_grammar(analysis.resolved_profile().unwrap().grammar);
    assert_eq!(source.as_bytes().get(row.span.end() as usize), Some(&b'}'));
    let Some(WrittenCellOccurrence::Written(selected)) = written_cell_occurrence(
        source,
        row.span,
        &row.qualified_name,
        "::app::old(x)",
        WrittenNamePurpose::Variable(config),
    ) else {
        panic!("{row:?}")
    };
    assert_eq!(source.get(selected.as_range()), Some("old(x)"));
    let cursor = source.find("${").unwrap();
    for style in [
        tcl_dialect::BracedVarStyle::FirstClose,
        tcl_dialect::BracedVarStyle::Tcl9Nesting,
    ] {
        let mut actual = config;
        actual.braced_var = style;
        let extent = Span::new(u32::try_from(cursor).unwrap(), row.span.end());
        let Some(WrittenCellOccurrence::Written(selected)) = written_cell_occurrence(
            source,
            extent,
            "::app::old(x)::v",
            "::app::old(x)",
            WrittenNamePurpose::Variable(actual),
        ) else {
            panic!("{style:?}")
        };
        assert_eq!(source.get(selected.as_range()), Some("old(x)"));
    }
    let original = "${::app::old{a}b::v}";
    let mut nesting = config;
    nesting.braced_var = tcl_dialect::BracedVarStyle::Tcl9Nesting;
    let span = Span::new(0, u32::try_from(original.len() - 1).unwrap());
    let Some(WrittenCellOccurrence::Written(selected)) = written_cell_occurrence(
        original,
        span,
        "::app::old{a}b::v",
        "::app::old{a}b",
        WrittenNamePurpose::Variable(nesting),
    ) else {
        panic!("nesting original header")
    };
    assert_eq!(original.get(selected.as_range()), Some("old{a}b"));
    let mut first_close = config;
    first_close.braced_var = tcl_dialect::BracedVarStyle::FirstClose;
    assert!(
        written_cell_occurrence(
            original,
            span,
            "::app::old{a}b::v",
            "::app::old{a}b",
            WrittenNamePurpose::Variable(first_close)
        )
        .is_none()
    );
    let malformed = "${::app::old(x)::v";
    assert!(
        written_cell_occurrence(
            malformed,
            Span::new(0, u32::try_from(malformed.len()).unwrap()),
            "::app::old(x)::v",
            "::app::old(x)",
            WrittenNamePurpose::Variable(config)
        )
        .is_none()
    );
}

// Source test: namespace_rename::tests::logical_namespace_forget_rename_retains_complete_source_and_hazard_guards
#[test]
fn namespace_rename_10_logical_namespace_forget_rename_retains_complete_source_and_hazard_guards() {
    crate::install_surfaces();
    // naming.editor.logical-written-component-geometry
    // docs/design/analysis/name-resolution-proofs/logical-written-component-geometry.md
    let source = "namespace eval 茶 {}\nnamespace forget ::茶::*\n";
    let analysis = tcl_irules::analyser().analyse(source, "tcl");
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    assert!(analysis.allows_lexical_declaration_advice());
    assert_eq!(analysis.namespace_forgets.len(), 1);
    let edits = namespace_rename_edits(source, profile, &analysis, "::茶", "box").unwrap();
    assert_eq!(edits.len(), 2);
    let index = LineIndex::new(source);
    for edit in edits {
        let start = offset_at(
            &index,
            source,
            edit.range.start_line,
            edit.range.start_character,
        );
        let end = offset_at(
            &index,
            source,
            edit.range.end_line,
            edit.range.end_character,
        );
        assert_eq!(&source[start..end], "茶");
        assert_eq!(edit.new_text, "box");
    }
    assert!(
        namespace_rename_edits(
            "namespace eval 茶 {}\nnamespace forget ::茶::other\n",
            profile,
            &analysis,
            "::茶",
            "box"
        )
        .is_err()
    );
    let hazardous = "namespace eval 茶 {}\nafter 0 {::茶::callback}";
    let unknown = tcl_irules::analyser().analyse(hazardous, "tcl");
    assert!(namespace_rename_edits(hazardous, profile, &unknown, "::茶", "box").is_err());
    assert_eq!(tcl_syntax::naming::qualify("::茶:::", "*"), "::茶:::::*");
    assert_eq!(tcl_syntax::naming::qualify("::", "*"), "::*");
}

// Source test: namespace_rename::tests::logical_namespace_rename_maps_source_and_refuses_failed_occurrence_coverage
#[test]
fn namespace_rename_11_logical_namespace_rename_maps_source_and_refuses_failed_occurrence_coverage()
{
    crate::install_surfaces();
    // naming.editor.logical-written-component-geometry
    // docs/design/analysis/name-resolution-proofs/logical-written-component-geometry.md
    let source = "namespace eval ::::app:::old {}\nset ::::app::::old:::v 1\n";
    let analysis = tcl_irules::analyser().analyse(source, "tcl");
    assert!(analysis.allows_lexical_declaration_advice());
    let profile = analysis.resolved_profile().unwrap();
    let edits = namespace_rename_edits(source, profile, &analysis, "::app::old", "new").unwrap();
    assert_eq!(edits.len(), 2);
    let index = LineIndex::new(source);
    let mut changed = source.to_owned();
    let mut ranges = edits
        .iter()
        .map(|edit| {
            let start = offset_at(
                &index,
                source,
                edit.range.start_line,
                edit.range.start_character,
            );
            let end = offset_at(
                &index,
                source,
                edit.range.end_line,
                edit.range.end_character,
            );
            assert_eq!(source.get(start..end), Some("old"));
            (start, end, edit.new_text.as_str())
        })
        .collect::<Vec<_>>();
    ranges.sort_by_key(|(start, _, _)| std::cmp::Reverse(*start));
    for (start, end, replacement) in ranges {
        changed.replace_range(start..end, replacement);
    }
    assert_eq!(
        changed,
        "namespace eval ::::app:::new {}\nset ::::app::::new:::v 1\n"
    );
    let cursor = u32::try_from(source.find("old").unwrap()).unwrap();
    assert_eq!(
        source.get(
            namespace_segment_at(source, &analysis, cursor, "::app::old")
                .unwrap()
                .as_range()
        ),
        Some("old")
    );
    assert!(namespace_segment_at(&format!("#{source}"), &analysis, cursor, "::app::old").is_none());
    for dialect in [
        "tcl8.4",
        "tcl8.5",
        "tcl8.6",
        "tcl9.0",
        "tcl9.1",
        "jim",
        "f5-irules",
    ] {
        let native = tcl_irules::analyser().analyse(source, dialect);
        assert!(!native.allows_lexical_declaration_advice(), "{dialect}");
    }
}

// Source test: namespace_rename::tests::tn_a_braced_dollar_entry_is_a_literal_path
#[test]
fn namespace_rename_14_tn_a_braced_dollar_entry_is_a_literal_path() {
    crate::install_surfaces();
    let src = "namespace eval ::old { proc p {} {} }\n\
                   namespace eval ::user { namespace path {::a ::b} }\n";
    assert!(renamed(src, "::old", "new").is_ok());

    // Preserve the original control and add the discriminating literal
    // spelling: the braced `$` belongs to the namespace name, not a read.
    let dollar_src = "namespace eval ::old { proc p {} {} }\n\
                          namespace eval ::user { namespace path {::$ns ::a} }\n";
    assert!(renamed(dollar_src, "::old", "new").is_ok());
}

// Source test: namespace_rename::tests::tn_a_computed_namespace_word_elsewhere_does_not_refuse
#[test]
fn namespace_rename_15_tn_a_computed_namespace_word_elsewhere_does_not_refuse() {
    crate::install_surfaces();
    let src = "namespace eval ::old { variable v 1 }\n\
                   proc mk {ns} { namespace eval ::other::$ns { variable w 2 } }\n";
    assert!(
        renamed(src, "::old", "new").is_ok(),
        "`::other::$ns` cannot name `::old`",
    );
}

// Source test: namespace_rename::tests::tn_a_same_tailed_sibling_namespace_is_untouched
#[test]
fn namespace_rename_16_tn_a_same_tailed_sibling_namespace_is_untouched() {
    crate::install_surfaces();
    let src = "namespace eval ::a::old { proc p {} {} }\n\
                   namespace eval ::b::old { proc p {} {} }\n\
                   puts [::b::old::p]\n";
    let out = renamed(src, "::a::old", "new").expect("rename");
    assert!(out.contains("namespace eval ::a::new"), "{out}");
    assert!(out.contains("namespace eval ::b::old"), "{out}");
    assert!(out.contains("[::b::old::p]"), "{out}");
}

// Source test: namespace_rename::tests::tn_an_unattributed_name_elsewhere_does_not_refuse
#[test]
fn namespace_rename_17_tn_an_unattributed_name_elsewhere_does_not_refuse() {
    crate::install_surfaces();
    let src = "namespace eval ::old { proc tick {} {} }\n\
                   set handlers [list ::other::tick]\n";
    assert!(renamed(src, "::old", "new").is_ok());
}

// Source test: namespace_rename::tests::tn_an_unrelated_namespace_path_neither_moves_nor_refuses
#[test]
fn namespace_rename_18_tn_an_unrelated_namespace_path_neither_moves_nor_refuses() {
    crate::install_surfaces();
    let src = "namespace eval ::old { proc p {} {} }\n\
                   namespace eval ::user { namespace path {::a ::b} }\n";
    let out = renamed(src, "::old", "new").expect("an unrelated path must not refuse");
    assert!(out.contains("namespace path {::a ::b}"), "{out}");
}

// Source test: namespace_rename::tests::tp_refuses_a_computed_namespace_path
#[test]
fn namespace_rename_19_tp_refuses_a_computed_namespace_path() {
    crate::install_surfaces();
    for src in [
        "namespace eval ::old { proc p {} {} }\n\
             namespace eval ::user { namespace path $paths }\n",
        "namespace eval ::old { proc p {} {} }\n\
             namespace eval ::user { namespace path \"$ns ::a\" }\n",
    ] {
        let reason = renamed(src, "::old", "new").expect_err("a computed path must refuse");
        assert!(reason.contains("namespace path"), "{reason}");
        assert!(reason.contains("computed at run time"), "{reason}");
    }
}

// Source test: namespace_rename::tests::tp_refuses_a_computed_namespace_target
#[test]
fn namespace_rename_20_tp_refuses_a_computed_namespace_target() {
    crate::install_surfaces();
    let src = "namespace eval ::old { variable v 1 }\n\
                   proc mk {ns} { namespace eval $ns { variable w 2 } }\n";
    let reason = renamed(src, "::old", "new").expect_err("a computed target must refuse");
    assert!(reason.contains("computed at run time"), "{reason}");
}

// Source test: namespace_rename::tests::tp_refuses_an_unattributed_embedded_name
#[test]
fn namespace_rename_21_tp_refuses_an_unattributed_embedded_name() {
    crate::install_surfaces();
    let src = "namespace eval ::old { proc tick {} {} }\n\
                   set handlers [list ::old::tick]\n";
    let reason = renamed(src, "::old", "new").expect_err("an embedded name must refuse");
    assert!(reason.contains("cannot attribute"), "{reason}");
}

// Source test: namespace_rename::tests::tp_renames_an_implicitly_created_namespace_through_its_deeper_block
#[test]
fn namespace_rename_22_tp_renames_an_implicitly_created_namespace_through_its_deeper_block() {
    crate::install_surfaces();
    let src = "namespace eval ::p::q::r { proc f {} {} }\nputs [::p::q::r::f]\n";
    let out = renamed(src, "::p::q", "z").expect("rename");
    assert!(out.contains("namespace eval ::p::z::r"), "{out}");
    assert!(out.contains("[::p::z::r::f]"), "{out}");
}

// Source test: namespace_rename::tests::tp_rewrites_a_name_inside_a_walked_callback_body
#[test]
fn namespace_rename_23_tp_rewrites_a_name_inside_a_walked_callback_body() {
    crate::install_surfaces();
    let src = "namespace eval ::old { proc tick {} {} }\n\
                   after 0 {::old::tick}\n";
    let out = renamed(src, "::old", "new").expect("a walked body is attributed");
    assert!(out.contains("after 0 {::new::tick}"), "{out}");
}

// Source test: namespace_rename::tests::tp_rewrites_a_namespace_path_entry
#[test]
fn namespace_rename_24_tp_rewrites_a_namespace_path_entry() {
    crate::install_surfaces();
    let src = "namespace eval ::old { proc p {} { return P } ; namespace export p }\n\
                   namespace eval ::user { namespace path {::old}\n\
                   \x20   proc use {} { return [p] } }\n\
                   puts [::user::use]\n";
    let out = renamed(src, "::old", "new").expect("a literal path entry is rewritable");
    assert!(out.contains("namespace path {::new}"), "{out}");
    assert!(out.contains("namespace eval ::new {"), "{out}");
}

// Source test: namespace_rename::tests::tp_rewrites_a_relatively_written_namespace_path_entry
#[test]
fn namespace_rename_25_tp_rewrites_a_relatively_written_namespace_path_entry() {
    crate::install_surfaces();
    let src = "namespace eval ::app {\n\
                   \x20   namespace eval old { proc p {} {} }\n\
                   \x20   namespace path {old}\n\
                   }\n";
    let out = renamed(src, "::app::old", "new").expect("rename");
    assert!(out.contains("namespace path {new}"), "{out}");
}

// Source test: namespace_rename::tests::tp_rewrites_a_relatively_written_segment_only
#[test]
fn namespace_rename_26_tp_rewrites_a_relatively_written_segment_only() {
    crate::install_surfaces();
    let src = "namespace eval ::app {\n\
                   \x20   namespace eval old { proc p {} { return P } }\n\
                   \x20   proc use {} { return [old::p] }\n\
                   }\n";
    let out = renamed(src, "::app::old", "new").expect("rename");
    assert!(out.contains("namespace eval new {"), "{out}");
    assert!(out.contains("[new::p]"), "{out}");
    assert!(
        out.contains("namespace eval ::app {"),
        "the parent is untouched: {out}"
    );
}

// Source test: namespace_rename::tests::tp_rewrites_an_import_pattern
#[test]
fn namespace_rename_27_tp_rewrites_an_import_pattern() {
    crate::install_surfaces();
    let src = "namespace eval ::old { proc p {} {} ; namespace export p }\n\
                   namespace eval ::user { namespace import ::old::p }\n";
    let out = renamed(src, "::old", "new").expect("rename");
    assert!(out.contains("namespace import ::new::p"), "{out}");
    // The export pattern is unqualified and names no namespace, so it is
    // untouched — a `::`-qualified export is a hard error in real Tcl.
    assert!(out.contains("namespace export p"), "{out}");
}

// Source test: namespace_rename::tests::tp_rewrites_every_written_spelling_of_the_namespace
#[test]
fn namespace_rename_28_tp_rewrites_every_written_spelling_of_the_namespace() {
    crate::install_surfaces();
    let src = "namespace eval ::old {\n\
                   \x20   variable v 1\n\
                   \x20   proc p {} { return P }\n\
                   }\n\
                   namespace eval ::old { proc q {} { return Q } }\n\
                   puts $::old::v\n\
                   puts [::old::p]\n\
                   namespace children ::old\n";
    let out = renamed(src, "::old", "new").expect("a clean document must rename");
    assert!(!out.contains("::old"), "no spelling may be left: {out}");
    assert_eq!(out.matches("::new").count(), 5, "{out}");
    // The unqualified names inside the block are untouched — they still
    // resolve to the same cells after the block's own name changes.
    assert!(
        out.contains("variable v 1") && out.contains("proc p {}"),
        "{out}"
    );
}

// Source test: namespace_rename::tests::tp_rewrites_only_the_matching_namespace_path_entries
#[test]
fn namespace_rename_29_tp_rewrites_only_the_matching_namespace_path_entries() {
    crate::install_surfaces();
    let src = "namespace eval ::old { proc p {} {} }\n\
                   namespace eval ::keep { proc q {} {} }\n\
                   namespace eval ::user { namespace path {::keep ::old::deep ::other} }\n";
    let out = renamed(src, "::old", "new").expect("rename");
    assert!(
        out.contains("namespace path {::keep ::new::deep ::other}"),
        "{out}"
    );
}
