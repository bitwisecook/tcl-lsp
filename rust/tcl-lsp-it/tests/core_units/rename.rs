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

use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_dialect::model::{Family, SurfaceLayer};
use tcl_ide_edit::rename::{
    TextEdit, WorkspaceTextEdit, conditional_variable_rename_with_diagnosis,
    cross_document_symbol_edits, method_target_with_access, method_target_with_access_in_workspace,
    namespace_variable_rename_edits, prepare_conditional_variable_rename, prepare_rename, rename,
    rename_with_diagnosis, untargeted_member_rename_target, workspace_symbol_rename_edits,
};
use tcl_ide_model::positions::LspRange;
use tcl_lexer::LineIndex;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::CommandRegistry;

mod commands;
mod member_hazards;
mod member_targets;
mod members;
mod namespace_variables;
mod override_families;
mod prepare_and_validation;
mod typed_namespace_variables;
mod variables;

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
        crate::rename_host::rename_analysis(&analyse(source)),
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

// Source test: rename::conditional_source_alpha_tests::conditional_source_alpha_preserves_supplementary_unicode_source_geometry
#[test]
fn rename_000_conditional_source_alpha_preserves_supplementary_unicode_source_geometry() {
    crate::install_surfaces();
    let source = "set {café🙂} 1\nputs ${café🙂}\n";
    let analysis = analyse_logical(source);
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    assert!(
        rename_with_diagnosis(
            source,
            profile,
            1,
            7,
            "new",
            crate::rename_host::rename_analysis(&analysis),
            None
        )
        .is_err()
    );
    assert!(
        prepare_conditional_variable_rename(
            source,
            1,
            7,
            crate::rename_host::rename_analysis(&analysis)
        )
        .is_some()
    );
    let proposal = conditional_variable_rename_with_diagnosis(
        source,
        1,
        7,
        "new",
        crate::rename_host::rename_analysis(&analysis),
    )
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
            crate::rename_host::rename_analysis(&analysis),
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
    assert!(
        prepare_conditional_variable_rename(
            source,
            1,
            7,
            crate::rename_host::rename_analysis(&analysis)
        )
        .is_some()
    );
    let edits = conditional_variable_rename_with_diagnosis(
        source,
        1,
        7,
        "new",
        crate::rename_host::rename_analysis(&analysis),
    )
    .unwrap();
    assert_eq!(edits.edits.len(), 2);
    assert_eq!(edits.generated_source, "set {new} 1\nputs ${new}\n");
    assert!(
        conditional_variable_rename_with_diagnosis(
            &(source.to_owned() + " "),
            1,
            7,
            "new",
            crate::rename_host::rename_analysis(&analysis)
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
            conditional_variable_rename_with_diagnosis(
                source,
                line,
                6,
                "new",
                crate::rename_host::rename_analysis(&analysis)
            )
            .is_err(),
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
    let index = tcl_ide_workspace::workspace_index::WorkspaceIndex::from_documents([(
        "provider", &analysis,
    )]);
    assert!(index.allows_lexical_rename_advice());
    for replacement in ["", "::escape", "nested::escape", "has space", "$computed"] {
        assert_eq!(
            cross_document_symbol_edits("::original", replacement, &index, "caller"),
            [] as [tcl_ide_edit::rename::WorkspaceTextEdit; 0]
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
    let conditional = conditional_variable_rename_with_diagnosis(
        source,
        0,
        4,
        "changed",
        crate::rename_host::rename_analysis(&analysis),
    )
    .unwrap();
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
            crate::rename_host::rename_analysis(&analysis),
            None,
        ),
        [] as [tcl_ide_edit::rename::TextEdit; 0]
    );
    assert!(
        conditional_variable_rename_with_diagnosis(
            source,
            position.line,
            position.character.get(),
            "changed",
            crate::rename_host::rename_analysis(&analysis)
        )
        .is_err()
    );
}
