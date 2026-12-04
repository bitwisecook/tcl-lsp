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

use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_compiler::command_binding::ir::CommandTokens;
use tcl_compiler::registry_invocation::{
    original_authored_quiet_store_for_source_coverage,
    original_authored_result_completion_for_source_coverage,
};
use tcl_ide_edit::original_command_rename::{
    OriginalCommandRenameRefusal, original_command_rename_edits,
};
use tcl_ide_model::source_declaration::OriginalDeclarationIdentity;
use tcl_ide_names::declarations::OriginalDeclarationDocument;
use tcl_lexer::SourceMap;
use tcl_ide_edit::rename::WorkspaceTextEdit;
use tcl_source::segment::{SegmentedCommand, segment_commands_with_offset_and_config};

#[path = "original_command_rename_cut.rs"]
mod source_coverage;

fn source_tokens(
    source: &str,
    analysis: &AnalysisResult,
    command: &SegmentedCommand,
) -> CommandTokens {
    let mut tokens = CommandTokens::from_segmented(
        &SourceMap::new(source),
        analysis.body_lexer_config.unwrap(),
        command,
    );
    analysis
        .retained_command_realm()
        .unwrap()
        .stamp_original_tokens(&mut tokens);
    tokens
}

fn apply(source: &str, edits: &[WorkspaceTextEdit]) -> String {
    let mut result = source.to_owned();
    for edit in edits.iter().rev() {
        result.replace_range(edit.span.as_range(), &edit.new_text);
    }
    result
}

fn result_completion_command(
    source: &str,
    analysis: &AnalysisResult,
) -> tcl_source::segment::SegmentedCommand {
    let start = source.rfind("return ").unwrap();
    let end = source.rfind('}').unwrap();
    let commands = segment_commands_with_offset_and_config(
        &source[start..end],
        u32::try_from(start).unwrap(),
        analysis.body_lexer_config.unwrap().nested(),
    );
    assert_eq!(commands.len(), 1);
    commands.into_iter().next().unwrap()
}

#[test]
fn authored_result_completion_coverage_retains_nested_call_without_normal_grant() {
    crate::install_surfaces();
    let source = "proc host_old {value} { return $value }\nset host_marker \"🧪 café\"; proc host_caller {} {return [host_old 7]}\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let command = result_completion_command(source, &analysis);
    let tokens = source_tokens(source, &analysis, &command);
    let receipt =
        original_authored_result_completion_for_source_coverage(source, &analysis, &tokens)
            .expect("same current authored result grammar and original argument closure");
    assert!(receipt.is_for_analysis(&analysis));
    assert_eq!(
        receipt.invocation().effective.origins,
        [
            tcl_compiler::registry_invocation::InvocationWordOrigin::ResolvedHead,
            tcl_compiler::registry_invocation::InvocationWordOrigin::Written(1),
        ]
    );
    assert_eq!(receipt.argument_regions().len(), 1);
    let span = receipt.argument_regions()[0];
    assert_eq!(&source[span.as_range()], "host_old 7");
    let foreign = Analyser::new().analyse(source, "tcl8.6");
    assert!(!receipt.is_for_analysis(&foreign));
    assert!(
        tcl_compiler::registry_invocation::original_authored_result_completion_for_source_coverage(
            source, &foreign, &tokens,
        )
        .is_none()
    );
    let mut stale = analysis.clone();
    stale.resolved_input = Analyser::new().analyse(source, "tcl9.0").resolved_input;
    assert!(
        tcl_compiler::registry_invocation::original_authored_result_completion_for_source_coverage(
            source, &stale, &tokens,
        )
        .is_none()
    );
    assert!(
        tcl_compiler::registry_invocation::original_authored_result_completion_for_source_coverage(
            "proc host_caller {} {return OTHER}",
            &analysis,
            &tokens,
        )
        .is_none()
    );
}

#[test]
fn authored_result_completion_coverage_refuses_unknown_shadowed_error_and_observer_inputs() {
    crate::install_surfaces();
    for source in [
        "proc host_caller {} {return [unknown_operation]}",
        "proc return args {puts OBS}; proc host_caller {} {return VALUE}",
        "proc host_caller {} {return -code error BAD}",
        "proc observer args {puts OBS}; proc host_caller {} {set value VALUE; trace add variable value read observer; return $value}",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let command = result_completion_command(source, &analysis);
        assert!(
            original_authored_result_completion_for_source_coverage(
                source,
                &analysis,
                &source_tokens(source, &analysis, &command),
            )
            .is_none(),
            "{source}"
        );
    }
}

#[test]
fn authored_result_completion_never_skips_nested_name_write_or_opaque_channel() {
    crate::install_surfaces();
    for nested in ["rename host_old moved", "puts VALUE"] {
        let source = format!(
            "proc host_old {{value}} {{return $value}}\nproc host_caller {{}} {{return [{nested}]}}\n"
        );
        // The nested command is judged exactly as when it is the whole
        // body: `rename host_old moved` refuses in both places, and
        // `puts VALUE`, which names no command, is accepted in both.
        let refused = |source: &str| {
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            let identity = OriginalDeclarationIdentity::for_procedure(
                "file:///nested.tcl",
                source,
                &analysis,
                analysis.original_procedure_declarations().next().unwrap(),
            )
            .unwrap();
            original_command_rename_edits(
                &[OriginalDeclarationDocument {
                    uri: "file:///nested.tcl",
                    source,
                    analysis: &analysis,
                }],
                &identity,
                "changed",
            )
            .is_err()
        };
        let whole_body = format!(
            "proc host_old {{value}} {{return $value}}\nproc host_caller {{}} {{{nested}}}\n"
        );
        assert_eq!(
            refused(&source),
            refused(&whole_body),
            "nested operation must not disappear from coverage: {nested}"
        );
        assert_eq!(refused(&source), nested.starts_with("rename"), "{nested}");
    }
}

#[test]
fn quiet_store_coverage_requires_actual_points_and_refuses_traced_foreign_source() {
    crate::install_surfaces();
    let source = "proc host_old {value} { return $value }\nset host_marker \"🧪 café\"; proc host_caller {} {return [host_old 7]}\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let command =
        segment_commands_with_offset_and_config(source, 0, analysis.body_lexer_config.unwrap())
            .remove(1);
    let tokens = source_tokens(source, &analysis, &command);
    let selected = original_authored_quiet_store_for_source_coverage(source, &analysis, &tokens)
        .expect("actual same-owner quiet store and complete handler");
    assert_eq!(
        selected.invocation().written_argument_roles(),
        vec![(0, tcl_registry::ArgRole::VarWrite)]
    );
    assert!(matches!(
        selected.invocation().facts.state_transitions,
        tcl_registry::StateTransitionKnowledge::UnknownInvocation
    ));
    let foreign = Analyser::new().analyse(source, "tcl8.6");
    assert!(
        tcl_compiler::registry_invocation::original_authored_quiet_store_for_source_coverage(
            source, &foreign, &tokens
        )
        .is_none()
    );
    assert!(
        tcl_compiler::registry_invocation::original_authored_quiet_store_for_source_coverage(
            "set host_marker OTHER",
            &analysis,
            &tokens
        )
        .is_none()
    );
    let mut wrong_input = analysis.clone();
    wrong_input.resolved_input = Analyser::new().analyse(source, "tcl9.0").resolved_input;
    assert!(
        tcl_compiler::registry_invocation::original_authored_quiet_store_for_source_coverage(
            source,
            &wrong_input,
            &tokens
        )
        .is_none()
    );
    for refused_source in [
        "proc set args {return VALUE}; set host_marker VALUE",
        "proc observer args {puts OBS}; trace add variable host_marker write observer; set host_marker VALUE",
        // #2427: a bare undefined command no longer widens the command table; an autoload index entry in view keeps this device unbounded.
        "set ::auto_index(unknown_op) {source lib.tcl}; unknown_op; set host_marker VALUE",
        "puts VALUE",
    ] {
        let refused = Analyser::new().analyse(refused_source, "tcl8.6");
        let last = segment_commands_with_offset_and_config(
            refused_source,
            0,
            refused.body_lexer_config.unwrap(),
        )
        .pop()
        .unwrap();
        assert!(
            original_authored_quiet_store_for_source_coverage(
                refused_source,
                &refused,
                &source_tokens(refused_source, &refused, &last),
            )
            .is_none(),
            "{refused_source}"
        );
    }
}

#[test]
fn original_command_rename_keeps_opaque_words_and_ignores_reporting_maps() {
    crate::install_surfaces();
    // Implementation contract: naming.source.original-jim-text-evaluation
    // docs/design/analysis/name-resolution-proofs/original-jim-text-evaluation.md
    // Implementation contract: naming.editor.original-command-rename-plans
    // docs/design/analysis/name-resolution-proofs/original-command-rename-plans.md
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        for name in ["helper", r"p\uD800"] {
            let source = format!("proc {name} {{argument}} {{return $argument}}\n{name} value\n");
            let mut analysis = Analyser::new().analyse(&source, dialect);
            analysis.all_procs.clear();
            analysis.global_scope.procs.clear();
            analysis.all_classes.clear();
            let row = analysis.original_procedure_declarations().next().unwrap();
            let identity = OriginalDeclarationIdentity::for_procedure(
                "file:///owner.tcl",
                &source,
                &analysis,
                row,
            )
            .unwrap();
            let documents = [OriginalDeclarationDocument {
                uri: "file:///owner.tcl",
                source: &source,
                analysis: &analysis,
            }];
            let edits = original_command_rename_edits(&documents, &identity, "changed")
                .unwrap_or_else(|refusal| panic!("{dialect}: {name}: {refusal:?}"));
            assert_eq!(edits.len(), 2, "{dialect}: {name}");
            assert_eq!(
                apply(&source, &edits),
                "proc changed {argument} {return $argument}\nchanged value\n"
            );
            assert!(analysis.all_procs.is_empty());
        }
    }
}

#[test]
fn original_command_rename_declines_stale_duplicate_collision_and_readonly_links() {
    crate::install_surfaces();
    // Implementation contract: naming.editor.original-command-rename-plans
    // docs/design/analysis/name-resolution-proofs/original-command-rename-plans.md
    let source = "proc helper {argument} {return $argument}\nhelper value\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let identity = OriginalDeclarationIdentity::for_procedure(
        "file:///owner.tcl",
        source,
        &analysis,
        analysis.original_procedure_declarations().next().unwrap(),
    )
    .unwrap();
    let owner = OriginalDeclarationDocument {
        uri: "file:///owner.tcl",
        source,
        analysis: &analysis,
    };
    assert_eq!(
        original_command_rename_edits(&[owner, owner], &identity, "changed"),
        Err(OriginalCommandRenameRefusal::AmbiguousOwner)
    );
    let equal_source_owner = OriginalDeclarationDocument {
        uri: "file:///independent.tcl",
        source,
        analysis: &analysis,
    };
    assert_eq!(
        original_command_rename_edits(&[owner, equal_source_owner], &identity, "changed"),
        Err(OriginalCommandRenameRefusal::AmbiguousOwner)
    );
    let displaced = format!("# displaced\n{source}");
    assert_eq!(
        original_command_rename_edits(
            &[OriginalDeclarationDocument {
                source: &displaced,
                ..owner
            }],
            &identity,
            "changed"
        ),
        Err(OriginalCommandRenameRefusal::StaleSource)
    );
    assert_eq!(
        original_command_rename_edits(&[owner], &identity, "return"),
        Err(OriginalCommandRenameRefusal::Collision)
    );
    assert_eq!(
        original_command_rename_edits(&[owner], &identity, "N::changed"),
        Err(OriginalCommandRenameRefusal::InvalidTail)
    );
    for source in [
        "proc helper {argument} {return $argument}\ninterp alias {} link {} helper\nlink value\n",
        "proc helper {argument} {return $argument}\nset selected helper\n$selected value\n",
        "proc helper {argument} {return $argument}\nafter idle {helper value}\n",
        "proc helper {argument} {return $argument}\ninfo body helper\n",
        "proc ::tcl::mathfunc::helper {argument} {return $argument}\nexpr {helper(1)}\n",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let identity = OriginalDeclarationIdentity::for_procedure(
            "file:///owner.tcl",
            source,
            &analysis,
            analysis.original_procedure_declarations().next().unwrap(),
        )
        .unwrap();
        let result = original_command_rename_edits(
            &[OriginalDeclarationDocument {
                uri: "file:///owner.tcl",
                source,
                analysis: &analysis,
            }],
            &identity,
            "changed",
        );
        assert!(
            result.is_err(),
            "unclosed name links must not emit a partial edit: {source}"
        );
    }
}
