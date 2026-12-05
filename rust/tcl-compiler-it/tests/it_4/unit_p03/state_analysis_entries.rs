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

//! Moved from `tcl-compiler/src/analyser/state/tests/analysis_entries.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::Analyser;
use tcl_diagnostics::analyser::types::*;
use tcl_lexer::Span;

// Incremental analysis differential oracle

/// A projection of `AnalysisResult` capturing the observable
/// identity an incremental analysis must preserve: sorted
/// `(code, start, end)` diagnostics, proc names, global vars, and
/// `(invocation name, start)` pairs.
type ResultProjection = (
    Vec<(String, u32, u32)>,
    Vec<String>,
    Vec<String>,
    Vec<(String, u32)>,
);

fn project_result(r: &AnalysisResult) -> ResultProjection {
    let mut diags: Vec<_> = r
        .diagnostics
        .iter()
        .map(|d| (d.code.to_string(), d.span.start(), d.span.end()))
        .collect();
    diags.sort();
    let mut procs: Vec<_> = r.all_procs.keys().cloned().collect();
    procs.sort();
    let mut vars: Vec<_> = r.global_scope.variables.keys().cloned().collect();
    vars.sort();
    let mut invs: Vec<_> = r
        .command_invocations
        .iter()
        .map(|i| (i.name.clone(), i.range.start()))
        .collect();
    invs.sort();
    (diags, procs, vars, invs)
}

/// A source shell keeps the analysed document and its resolved input and
/// interprets nothing: no invocation, declaration or diagnostic, where the
/// ordinary analysis of the same text records all three. Dialect-invariant;
/// run under Tcl 8.6.
#[test]
fn a_source_shell_keeps_the_document_and_interprets_nothing() {
    crate::install_surfaces();
    let source = "proc p {} { set x 1 }\np\nundefined_command_here\n";
    let shell = tcl_irules::analyser()
        .source_shell()
        .analyse(source, "tcl8.6");
    assert!(shell.is_source_shell());
    assert_eq!(shell.command_invocations.len(), 0);
    assert_eq!(shell.diagnostics.len(), 0);
    assert!(shell.resolved_input.is_some());
    let image = shell
        .retained_command_realm()
        .and_then(tcl_binding::realm::CommandBindingRealm::original_source_image)
        .expect("the shell retains the document");
    assert_eq!(image.bytes(), source.as_bytes());

    let analysed = tcl_irules::analyser().analyse(source, "tcl8.6");
    assert!(!analysed.is_source_shell());
    assert_ne!(analysed.command_invocations.len(), 0);
    assert_ne!(analysed.diagnostics.len(), 0);
}

#[test]
fn original_incremental_completeness_retains_the_supplied_parser_configuration() {
    crate::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Incremental source analysis must converge; this grants no entry.
    let environment = tcl_registry::model::ingress::resolve_environment("tcl9.1");
    let previous = "puts before";
    let source = "puts \"${a{}\"";
    for braced_var in [
        tcl_lexer::BracedVarStyle::FirstClose,
        tcl_lexer::BracedVarStyle::Tcl9Nesting,
    ] {
        let config = tcl_lexer::LexerConfig {
            braced_var,
            ..tcl_lexer::LexerConfig::for_file_grammar(environment.grammar())
        };
        let input = tcl_model::input::ResolvedAnalysisInput::new(
            environment.analyser_profile(),
            environment.unit_profile(),
            environment.default_context_registry(),
            config,
        );
        let commands =
            tcl_source::segment::segment_commands_with_offset_and_config(previous, 0, config);
        let result = tcl_irules::analyser()
            .with_resolved_input(input.clone())
            .analyse_incremental(previous, &commands, source, "tcl9.1");
        let fresh = tcl_irules::analyser()
            .with_resolved_input(input.clone())
            .analyse(source, "tcl9.1");
        assert_eq!(result.resolved_input.as_ref(), Some(&input));
        assert_eq!(project_result(&result), project_result(&fresh));
    }
}

#[test]
fn retained_actual_input_does_not_borrow_a_presentation_overlay() {
    crate::install_surfaces();
    let environment = tcl_registry::model::ingress::resolve_environment("tcl");
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        environment.analyser_profile(),
        environment.unit_profile(),
        environment.default_context_registry(),
        tcl_lexer::LexerConfig::default().with_grammar(environment.grammar()),
    );
    let mut analyser = tcl_irules::analyser()
        .with_resolved_input(input.clone())
        .with_pack_overlay(u64::MAX);
    let result = analyser.analyse("proc retained {} {}", "tcl9.1");
    assert!(result.analysis_context_unavailable.is_none());
    assert_eq!(result.resolved_input.as_ref(), Some(&input));
    assert!(result.all_procs.contains_key("::retained"));
}

#[test]
fn unknown_lexer_warning_maps_to_e200() {
    crate::install_surfaces();
    // An unterminated `$arr(idx` array index makes the lexer emit a
    // "missing )" warning, which has no dedicated recovery code — it
    // must surface as the catch-all E200 (not be silently dropped).
    let mut a = tcl_irules::analyser();
    let r = a.analyse("set x $arr(idx\n", "tcl8.6");
    let e200 = r.diagnostics.iter().find(|d| d.code == DiagCode::E200);
    assert!(
        e200.is_some_and(|d| d.message == "missing )"),
        "{:?}",
        r.diagnostics
    );
}

#[test]
fn analyse_empty_source_is_empty_result() {
    crate::install_surfaces();
    let mut a = tcl_irules::analyser();
    let r = a.analyse("", "tcl");
    assert_eq!(r.all_procs.len(), 0);
    assert_eq!(
        r.diagnostics,
        [] as [tcl_diagnostics::analyser::types::Diagnostic; 0]
    );
}

#[test]
fn analyse_threads_file_suppression_into_disabled_diagnostics() {
    crate::install_surfaces();
    // ``# tcl-lsp: disable=W210,W211`` at the top of the file
    // must merge into ``self.disabled_diagnostics`` so
    // emitters honour the suppression.
    let mut a = tcl_irules::analyser();
    let _ = a.analyse("# tcl-lsp: disable=W210,W211\nproc foo {} {}\n", "tcl");
    assert!(a.disabled_diagnostics.contains("W210"));
    assert!(a.disabled_diagnostics.contains("W211"));
}

#[test]
fn original_next_line_noqa_matches_all_actual_analyser_ingresses() {
    crate::install_surfaces();
    // naming.core.original-comment-source-context
    // docs/design/analysis/name-resolution-proofs/core-original-comment-source-context.md
    let source = "# tcl-lsp: stubs-begin\n# tcl-lsp: stub hold {script:body}\n# tcl-lsp: stubs-end\nhold {\n# noqa: W210\n# comment-only\n}\n";
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let commands = tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config);
    let full = tcl_irules::analyser().analyse(source, profile.name);
    let (chunked, _) =
        tcl_irules::analyser().analyse_chunked(source, vec![commands.clone()], profile.name);
    let snapshot = tcl_irules::analyser().analyse_commands(source, &commands, profile.name, true);
    let isolated = tcl_irules::analyser().analyse_per_item(source, profile.name);
    assert!(full.suppressed_lines.get(&5).unwrap().contains("W210"));
    for result in [chunked, snapshot, isolated] {
        assert_eq!(result.suppressed_lines, full.suppressed_lines);
    }
}

#[test]
fn analyse_threads_next_line_noqa_into_suppressed_lines() {
    crate::install_surfaces();
    // A ``# noqa`` comment on its own line must seed
    // ``suppressed_lines`` for the *following* line via the
    // ``parse_noqa_line_suppressions`` pre-scan.  Line 0 carries
    // the ``# noqa`` directive so line 1 should be in the map.
    let mut a = tcl_irules::analyser();
    let r = a.analyse("# noqa\nset x 1\n", "tcl");
    let codes = r.suppressed_lines.get(&1).expect("line 1 entry");
    assert!(codes.contains("*"));
}

#[test]
fn analyse_chunked_threads_next_line_noqa_into_suppressed_lines() {
    // Same wiring through ``analyse_chunked`` — the LSP's
    // primary incremental entry point.
    use tcl_source::segment::SegmentedCommand;
    crate::install_surfaces();
    let mut a = tcl_irules::analyser();
    let cmds: Vec<Vec<SegmentedCommand>> = vec![Vec::new()];
    let (r, _) = a.analyse_chunked("# noqa: W210\nset x 1\n", cmds, "tcl");
    let codes = r.suppressed_lines.get(&1).expect("line 1 entry");
    assert!(codes.contains("W210"));
}

#[test]
fn analyse_commands_threads_next_line_noqa_into_suppressed_lines() {
    // Same wiring through ``analyse_commands`` — the snapshot-
    // restore entry point.
    use tcl_source::segment::SegmentedCommand;
    crate::install_surfaces();
    let mut a = tcl_irules::analyser();
    let cmds: Vec<SegmentedCommand> = Vec::new();
    let r = a.analyse_commands("# noqa: W210\nset x 1\n", &cmds, "tcl", true);
    let codes = r.suppressed_lines.get(&1).expect("line 1 entry");
    assert!(codes.contains("W210"));
}

#[test]
fn analyse_file_suppression_unions_with_constructor_codes() {
    // Constructor-provided codes must survive file-suppression
    // merging — the two sources are unioned, not replaced.
    use std::collections::HashSet;
    crate::install_surfaces();
    let preconfigured: HashSet<String> = ["W120"].iter().map(|s| (*s).to_string()).collect();
    let mut a = Analyser::with_disabled_diagnostics(preconfigured);
    let _ = a.analyse("# tcl-lsp: disable=W210\n", "tcl");
    assert!(a.disabled_diagnostics.contains("W120"));
    assert!(a.disabled_diagnostics.contains("W210"));
}

#[test]
fn analyse_runs_dedupe_and_disabled_filter_at_end() {
    crate::install_surfaces();
    // End-to-end: ``proc set {} {}`` emits W113.
    // ``# tcl-lsp: disable=W113`` at the top of the source
    // should silence it via ``apply_disabled_diagnostics``.
    let mut a = tcl_irules::analyser();
    let r = a.analyse("# tcl-lsp: disable=W113\nproc set {} {}\n", "tcl");
    assert!(
        !r.diagnostics.iter().any(|d| d.code == DiagCode::W113),
        "W113 should be silenced by file-suppression directive",
    );
}

#[test]
fn analyse_dedupes_back_to_back_identical_diagnostics() {
    crate::install_surfaces();
    // Two identical W113 emissions for the same proc name
    // should collapse to one.
    let mut a = tcl_irules::analyser();
    let r = a.analyse("proc set {} {}\nproc set {} {}\n", "tcl");
    // Re-defining ``set`` twice means handle_proc emits W113
    // twice — but the second emission is at a *different*
    // span (different proc-name token), so dedupe leaves
    // them both; the test that follows pins the actual count.
    let w113s: Vec<_> = r
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagCode::W113)
        .collect();
    assert_eq!(
        w113s.len(),
        2,
        "two distinct ``proc set`` definitions → two distinct W113s at different spans",
    );
}

#[test]
fn analyse_records_source_text_for_handler_re_slicing() {
    crate::install_surfaces();
    // Handlers re-slice ``self.source`` via spans returned by the
    // segmenter; the field must be populated at the top of
    // ``analyse``.
    let mut a = tcl_irules::analyser();
    let _ = a.analyse("set x 1", "tcl");
    assert_eq!(&*a.source, "set x 1");
}

#[test]
fn analyse_records_dialect_for_w113_and_emitter_use() {
    crate::install_surfaces();
    // Handlers (W113 shadow check, dialect-only emitters) read
    // ``self.dialect()`` directly.  The field must be populated at
    // the top of ``analyse``.
    let mut a = tcl_irules::analyser();
    let _ = a.analyse("", "f5-irules");
    assert_eq!(a.dialect(), "f5-irules");
    assert!(a.profile.is_irules());
}

#[test]
fn analyse_commands_pre_segmented_records_proc() {
    // ``analyse_commands`` is the incremental entry — same
    // dispatcher as ``analyse``, but without re-segmentation.
    // Smoke-test that a pre-segmented chunk records its proc.
    use tcl_source::segment::segment_commands;
    crate::install_surfaces();
    let source = "proc foo {} {}";
    let commands = segment_commands(source);
    let mut a = tcl_irules::analyser();
    let r = a.analyse_commands(source, &commands, "tcl", true);
    assert!(r.all_procs.contains_key("::foo"));
}

#[test]
fn analyse_commands_fires_stray_close_bracket() {
    // The incremental / chunked path runs the E100 stray-`]`
    // check too, matching `analyse`.
    use tcl_source::segment::segment_commands;
    crate::install_surfaces();
    let source = "puts foo]";
    let commands = segment_commands(source);
    let mut a = tcl_irules::analyser();
    let r = a.analyse_commands(source, &commands, "tcl", true);
    assert_eq!(
        r.diagnostics
            .iter()
            .filter(|d| d.code == DiagCode::E100)
            .count(),
        1,
        "expected one E100; got {:?}",
        r.diagnostics
            .iter()
            .map(|d| d.code.to_string())
            .collect::<Vec<_>>(),
    );
}

#[test]
fn analyse_chunked_returns_per_chunk_snapshots() {
    // ``analyse_chunked`` returns one snapshot per chunk.
    // Two chunks → two snapshots; the second snapshot
    // captures cumulative state.
    use tcl_source::segment::segment_commands;
    crate::install_surfaces();
    let source = "set x 1\nproc foo {} {}";
    // Chunks carry the document's own offsets.
    let mut commands = segment_commands(source).into_iter();
    let chunk1 = vec![commands.next().unwrap()];
    let chunk2: Vec<_> = commands.collect();
    let mut a = tcl_irules::analyser();
    let (r, snapshots) = a.analyse_chunked(source, vec![chunk1, chunk2], "tcl");
    assert_eq!(snapshots.len(), 2);
    // After chunk 1, x is in scope.
    assert!(snapshots[0].result.global_scope.variables.contains_key("x"));
    // After chunk 2, foo is in all_procs.
    assert!(snapshots[1].result.all_procs.contains_key("::foo"));
    // The final result has both.
    assert!(r.global_scope.variables.contains_key("x"));
    assert!(r.all_procs.contains_key("::foo"));
}

#[test]
fn analyse_commands_finalise_false_skips_diagnostic_tail() {
    // When ``finalise=false``, the dedupe/disabled-codes
    // filters don't run — useful for partial-snapshot paths
    // where the tail is deferred.
    use tcl_source::segment::segment_commands;
    crate::install_surfaces();
    let source = "proc set {} {}"; // would normally trip W113
    let commands = segment_commands(source);
    let mut a = tcl_irules::analyser();
    a.profile = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
    let r = a.analyse_commands(source, &commands, "tcl", false);
    // W113 was emitted by handle_proc but the tail didn't
    // run, so apply_disabled_diagnostics / dedupe didn't
    // touch the diag list.  The diag is still there.
    assert!(r.diagnostics.iter().any(|d| d.code == DiagCode::W113));
}

#[test]
fn analyse_chunked_seeds_file_suppression_minus_one_sentinel() {
    // ``analyse`` populates ``result.suppressed_lines[-1]`` with
    // the file-level ``# tcl-lsp: disable=`` set; verify
    // ``analyse_chunked`` does the same so consumers see the
    // file-wide directives via the same surface regardless of
    // which entry point dispatched.
    use tcl_source::segment::SegmentedCommand;
    crate::install_surfaces();
    let mut a = tcl_irules::analyser();
    let cmds: Vec<Vec<SegmentedCommand>> = vec![Vec::new()];
    let (r, _) = a.analyse_chunked("# tcl-lsp: disable=W210,W211\nset x 1\n", cmds, "tcl");
    let codes = r.suppressed_lines.get(&-1).expect("-1 sentinel");
    assert!(codes.contains("W210"));
    assert!(codes.contains("W211"));
}

#[test]
fn analyse_commands_seeds_file_suppression_minus_one_sentinel() {
    // Same assertion through ``analyse_commands`` — the
    // snapshot-restore entry point.
    use tcl_source::segment::SegmentedCommand;
    crate::install_surfaces();
    let mut a = tcl_irules::analyser();
    let cmds: Vec<SegmentedCommand> = Vec::new();
    let r = a.analyse_commands(
        "# tcl-lsp: disable=W210,W211\nset x 1\n",
        &cmds,
        "tcl",
        true,
    );
    let codes = r.suppressed_lines.get(&-1).expect("-1 sentinel");
    assert!(codes.contains("W210"));
    assert!(codes.contains("W211"));
}

#[test]
fn analyse_incremental_falls_back_on_incomplete_and_stubs() {
    crate::install_surfaces();
    let base = "set x 1\nputs hi\n";
    let prev = tcl_source::segment::segment_commands(base);
    // Incomplete (unterminated brace) -> full-analyse fallback, still
    // identical to a direct full analyse.
    let incomplete = "set x 1\nproc p {} {\n";
    let mut ai = tcl_irules::analyser();
    let inc = ai.analyse_incremental(base, &prev, incomplete, "tcl8.6");
    let mut af = tcl_irules::analyser();
    let full = af.analyse(incomplete, "tcl8.6");
    assert_eq!(project_result(&inc), project_result(&full));
    // Stub directive -> fallback path.
    let stubbed = "# tcl-lsp: stub mycmd\nmycmd a b\n";
    let mut ai2 = tcl_irules::analyser();
    let inc2 = ai2.analyse_incremental(base, &prev, stubbed, "tcl8.6");
    let mut af2 = tcl_irules::analyser();
    let full2 = af2.analyse(stubbed, "tcl8.6");
    assert_eq!(project_result(&inc2), project_result(&full2));
}

#[test]
fn original_prepared_input_records_the_file_boundary_and_preserves_supplied_config() {
    crate::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Original editing inputs; no runtime source or Native entry receipt.
    let source = "\u{feff}set name value";
    let mut default = tcl_irules::analyser();
    let prepared = default.prepare_analysis_input("tcl9.1").unwrap();
    assert_eq!(
        prepared.lexer_config().leading_bom,
        tcl_lexer::LeadingBom::Skip
    );
    let ordinary = tcl_irules::analyser().analyse(source, "tcl9.1");
    let retained = tcl_irules::analyser()
        .with_resolved_input(prepared.clone())
        .analyse(source, "presentation-only");
    assert_eq!(ordinary.resolved_input.as_ref(), Some(&prepared));
    assert_eq!(ordinary.body_lexer_config, Some(prepared.lexer_config()));
    assert!(ordinary.matches_original_source_image(
        &tcl_lexer::SourceImage::document(source),
        prepared.lexer_config(),
    ));
    assert!(retained.matches_original_source_image(
        &tcl_lexer::SourceImage::document(source),
        prepared.lexer_config(),
    ));
    assert_eq!(project_result(&ordinary), project_result(&retained));
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        prepared.lexer_config(),
    )
    .pop()
    .unwrap();
    assert_eq!(command.texts[0], "set");

    let environment = tcl_registry::model::ingress::resolve_environment("tcl9.1");
    let config = tcl_lexer::LexerConfig {
        leading_bom: tcl_lexer::LeadingBom::Content,
        braced_var: tcl_lexer::BracedVarStyle::FirstClose,
        ..tcl_lexer::LexerConfig::for_file_grammar(environment.grammar())
    };
    let supplied = tcl_model::input::ResolvedAnalysisInput::new(
        environment.analyser_profile(),
        environment.unit_profile(),
        environment.default_context_registry(),
        config,
    );
    let mut selected = tcl_irules::analyser().with_resolved_input(supplied.clone());
    assert_eq!(selected.prepare_analysis_input("tcl8.4").unwrap(), supplied);
    let result = selected.analyse(source, "tcl8.4");
    assert_eq!(result.resolved_input.as_ref(), Some(&supplied));
    assert_eq!(result.body_lexer_config, Some(config));
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        result.resolved_input.as_ref().unwrap().lexer_config(),
    )
    .pop()
    .unwrap();
    assert_eq!(command.texts[0], "\u{feff}set");
}

#[test]
fn original_whole_source_recovery_keeps_file_config_and_typed_warning_fields() {
    crate::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Original recovery/diagnostic streams, without entered-source admission.
    let source = "\u{feff}set x [foo bar\nputs done\n";
    let mut prepared = tcl_irules::analyser();
    let input = prepared.prepare_analysis_input("tcl9.1").unwrap();
    for supplied in [None, Some(input.clone())] {
        let mut analyser = supplied.as_ref().map_or_else(Analyser::new, |input| {
            tcl_irules::analyser().with_resolved_input(input.clone())
        });
        let result = analyser.analyse(source, "tcl9.1");
        let names: Vec<&str> = result
            .command_invocations
            .iter()
            .map(|invocation| invocation.name.as_str())
            .collect();
        assert!(names.contains(&"set"), "{names:?}");
        assert!(names.contains(&"puts"), "{names:?}");
        assert_eq!(
            result
                .diagnostics
                .iter()
                .filter(|d| d.code == DiagCode::E201)
                .count(),
            1,
            "{:?}",
            result.diagnostics
        );
        assert_eq!(result.resolved_input.as_ref(), Some(&input));
    }
    for (source, kind, code) in [
        (
            "\u{feff}set x {abc}def\n",
            tcl_lexer::ParseIssueKind::ExtraAfterBrace,
            DiagCode::E204,
        ),
        (
            "\u{feff}set y \"abc\"def\n",
            tcl_lexer::ParseIssueKind::ExtraAfterQuote,
            DiagCode::E205,
        ),
        (
            "\u{feff}puts ${foo\n",
            tcl_lexer::ParseIssueKind::MissingVariableBrace,
            DiagCode::E206,
        ),
    ] {
        let config = input.lexer_config();
        let (_, warnings) = tcl_lexer::Lexer::with_config(source, config)
            .tokenise_all_with_warnings()
            .unwrap();
        let warning = warnings
            .iter()
            .find(|warning| warning.kind == kind)
            .unwrap();
        let analysis = tcl_irules::analyser()
            .with_resolved_input(input.clone())
            .analyse(source, "display-only");
        let diagnostic = analysis
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code == code)
            .unwrap();
        assert_eq!(diagnostic.message, warning.message);
        assert_eq!(diagnostic.span, Span::new(warning.offset, warning.offset));
    }
}
