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

use tcl_core_types::DiagCode;
use tcl_ide_diagnostics::source_style::*;
fn no_disable() -> std::collections::HashSet<String> {
    std::collections::HashSet::new()
}
fn no_suppress() -> std::collections::HashMap<i32, std::collections::HashSet<String>> {
    std::collections::HashMap::new()
}

#[test]
fn line_lints_use_the_client_line_model_but_w118_sees_the_real_endings() {
    super::install_surfaces();
    // An old-Mac document: the editor (and `tclsh`, whose script channel
    // rewrites `\r` to `\n` before parsing) sees three lines, so the
    // trailing whitespace on the second one is a line-1 diagnostic — not
    // a column deep inside a single 30-character line.
    let src = "set a 1\rset b 2   \rset c 3\r";
    let diags = style_diagnostics(
        src,
        120,
        "\n",
        None,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let w112: Vec<_> = diags.iter().filter(|d| d.code == DiagCode::W112).collect();
    assert_eq!(w112.len(), 1, "{diags:?}");
    assert_eq!(w112[0].range.start_line, 1);
    assert_eq!(w112[0].range.start_character, 7);
    // W118 still reports the document's actual terminators.
    let w118: Vec<_> = diags.iter().filter(|d| d.code == DiagCode::W118).collect();
    assert_eq!(w118.len(), 1, "{diags:?}");
    assert_eq!(
        w118[0].message,
        "File uses CR line endings (3); expected LF"
    );
}

#[test]
fn w115_flags_comment_continuation_with_perline_fix() {
    super::install_surfaces();
    let src = "# first line \\\nsecond line\nputs ok";
    let diags = check_comment_continuation(src);
    assert_eq!(diags.len(), 1);
    let d = &diags[0];
    assert_eq!(d.code, DiagCode::W115);
    assert_eq!(d.severity, StyleSeverity::Warning);
    assert_eq!(d.range.start_line, 0);
    assert_eq!(d.range.end_line, 1);
    let fix = d.fix.as_ref().expect("W115 carries a fix");
    // First line loses its backslash; the swallowed line
    // becomes its own `#` comment.
    assert_eq!(fix.new_text, "# first line\n# second line");
    assert_eq!(fix.description, "Convert to per-line comments");
}

#[test]
fn w115_preserves_indent_and_existing_hash() {
    super::install_surfaces();
    let src = "    # head \\\n    # already\nbody";
    let diags = check_comment_continuation(src);
    assert_eq!(diags.len(), 1);
    let fix = diags[0].fix.as_ref().unwrap();
    // The continuation line already starts with `#`, so only
    // the indent is re-applied (no extra `# `).
    assert_eq!(fix.new_text, "    # head\n    # already");
}

#[test]
fn w115_reaches_a_proven_alias_proc_body() {
    super::install_surfaces();
    let src =
        "interp alias {} define {} proc\ndefine f {} {\n    # swallowed \\\n    puts hidden\n}\n";
    let diags = check_comment_continuation_for_dialect(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].range.start_line, 2);
    assert!(
        diags[0]
            .fix
            .as_ref()
            .is_some_and(|fix| fix.new_text.contains("# puts hidden"))
    );
}

#[test]
fn w115_reaches_a_switch_case_list_arm_in_a_command_substitution() {
    super::install_surfaces();
    let src = "set result [switch $kind {\n    alpha {\n        # swallowed \\\n        puts hidden\n    }\n}]\n";
    let diags = check_comment_continuation_for_dialect(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].code, DiagCode::W115);
    assert_eq!(diags[0].range.start_line, 2);
    let fix = diags[0].fix.as_ref().expect("W115 has an action vector");
    assert!(fix.new_text.contains("# puts hidden"), "{fix:?}");
}

#[test]
fn w115_skips_plain_comment() {
    super::install_surfaces();
    assert_eq!(
        check_comment_continuation("# normal comment\nputs hi"),
        [] as [tcl_ide_diagnostics::source_style::StyleDiagnostic; 0]
    );
}

#[test]
fn w115_trailing_space_breaks_the_continuation() {
    super::install_surfaces();
    assert_eq!(
        check_comment_continuation("# note \\ \nputs next\n"),
        [] as [tcl_ide_diagnostics::source_style::StyleDiagnostic; 0]
    );
}

#[test]
fn w115_uses_lexer_comment_positions_not_braced_or_quoted_data() {
    super::install_surfaces();
    let braced = "set payload {# hidden \\\nputs live}\n";
    let quoted = "set payload \"# hidden \\\nputs live\"\n";
    let tail = "set marker \"noqa\"; # ordinary comment \\\nputs live\n";
    assert_eq!(
        check_comment_continuation_for_dialect(
            braced,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile()
        ),
        [] as [tcl_ide_diagnostics::source_style::StyleDiagnostic; 0]
    );
    assert_eq!(
        check_comment_continuation_for_dialect(
            quoted,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile()
        ),
        [] as [tcl_ide_diagnostics::source_style::StyleDiagnostic; 0]
    );
    assert_eq!(
        check_comment_continuation_for_dialect(
            tail,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile()
        ),
        [] as [tcl_ide_diagnostics::source_style::StyleDiagnostic; 0]
    );
}

use tcl_diagnostics::analyser::AnalysisResult;

fn original_comment_registry() -> tcl_registry::CommandRegistry {
    fn reference_only(
        _args: tcl_registry::InvocationArguments<'_>,
    ) -> Vec<(u8, tcl_registry::ScriptTiming)> {
        vec![(0, tcl_registry::ScriptTiming::ReferenceOnly)]
    }
    let mut registry = tcl_registry::CommandRegistry::build_default();
    registry.insert(tcl_registry::CommandSpec {
        name: "hold-script",
        arity: tcl_registry::Arity::exact(1),
        arg_roles: &[(0, tcl_registry::ArgRole::Body)],
        ..tcl_registry::CommandSpec::DEFAULT
    });
    registry.insert(tcl_registry::CommandSpec {
        name: "reference-script",
        arity: tcl_registry::Arity::exact(1),
        arg_roles: &[(0, tcl_registry::ArgRole::Body)],
        script_timing_resolver: Some(reference_only),
        ..tcl_registry::CommandSpec::DEFAULT
    });
    registry
}

fn original_comment_analysis(source: &str) -> AnalysisResult {
    let profile = tcl_catalogue::profile_for_dialect("tcl8.6");
    let config = tcl_lexer::LexerConfig {
        strict_quoting: true,
        ..tcl_lexer::LexerConfig::for_file_grammar(profile.grammar)
    };
    let context = std::sync::Arc::new(
        tcl_catalogue::context_for_dialect_profile(profile)
            .with_command_store(original_comment_registry().snapshot().shared_registry()),
    );
    let input = tcl_model::input::ResolvedAnalysisInput::new(profile, profile, context, config);
    tcl_diagnostics::analyser::Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

#[test]
fn original_comment_facts_do_not_invent_body_or_physical_line_mapping() {
    super::install_surfaces();
    // naming.core.original-comment-source-context
    // docs/design/analysis/name-resolution-proofs/core-original-comment-source-context.md
    for source in [
        "unknown-body {\n# note \\\nputs hidden\n}\n",
        "proc hold-script {value} {}\nhold-script {\n# note \\\nputs hidden\n}\n",
        r#"hold-script "\u0023 note \\\nputs hidden\n""#,
        "hold-script {\n# note \\\nputs hidden\n}suffix\n",
        "hold-script {# inline \\\nputs hidden\n}\n",
    ] {
        let analysis = original_comment_analysis(source);
        assert!(
            check_comment_continuation_from_analysis(source, &analysis).is_empty(),
            "{source:?}"
        );
    }
}

#[test]
fn original_comment_facts_keep_actual_registry_config_and_reference_syntax() {
    super::install_surfaces();
    // naming.core.original-comment-source-context
    // docs/design/analysis/name-resolution-proofs/core-original-comment-source-context.md
    let source = "hold-script {\n    # café 😀 \\\n    puts hidden\n    puts visible\n}\nreference-script {\n    # reference \\\n    format hidden\n    format visible\n}\n";
    let analysis = original_comment_analysis(source);
    let facts = comment_facts_from_analysis(source, &analysis).unwrap();
    assert_eq!(
        facts.iter().map(|fact| fact.line).collect::<Vec<_>>(),
        [1, 6]
    );
    for fact in &facts {
        assert_eq!(source.get(fact.span.as_range()), Some(fact.text.as_str()));
    }
    assert!(analysis.body_lexer_config.unwrap().strict_quoting);
    let diags = check_comment_continuation_from_analysis(source, &analysis);
    assert_eq!(diags.len(), 2);
    assert_eq!(diags[0].range.start_line, 1);
    assert_eq!(
        diags[0].fix.as_ref().unwrap().new_text,
        "    # café 😀\n    # puts hidden"
    );
    assert!(
        check_comment_continuation_for_dialect(
            source,
            tcl_catalogue::profile_for_dialect("tcl8.6")
        )
        .is_empty(),
        "the static dialect store does not contain these actual custom schemas"
    );
}

#[test]
fn original_comment_facts_refuse_stale_source_input_and_config() {
    super::install_surfaces();
    // naming.core.original-comment-source-context
    // docs/design/analysis/name-resolution-proofs/core-original-comment-source-context.md
    let source = "hold-script {\n# note \\\nputs hidden\n}\n";
    let analysis = original_comment_analysis(source);
    assert_eq!(
        comment_facts_from_analysis(source, &analysis)
            .unwrap()
            .len(),
        1
    );
    assert!(comment_facts_from_analysis(&format!("{source} "), &analysis).is_none());
    let mut changed = analysis.clone();
    changed.body_lexer_config.as_mut().unwrap().strict_quoting = false;
    assert!(comment_facts_from_analysis(source, &changed).is_none());
    let mut changed = analysis.clone();
    changed.resolved_input = None;
    assert!(comment_facts_from_analysis(source, &changed).is_none());
    assert!(comment_facts_from_analysis(source, &AnalysisResult::default()).is_none());
    let mut changed = analysis.clone();
    let profile = tcl_catalogue::profile_for_dialect("tcl8.6");
    changed.resolved_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::context_for_profile(profile),
        analysis.body_lexer_config.unwrap(),
    ));
    assert!(
        comment_facts_from_analysis(source, &changed).is_none(),
        "same nominal dialect does not preserve the actual command store"
    );
}

#[test]
fn original_comment_facts_share_genuine_stub_body_source_geometry() {
    super::install_surfaces();
    // naming.core.original-comment-source-context
    // docs/design/analysis/name-resolution-proofs/core-original-comment-source-context.md
    let source = "# tcl-lsp: stubs-begin\n# tcl-lsp: stub hold {script:body}\n# tcl-lsp: stubs-end\nhold {\n    # café 😀 \\\n    puts hidden\n}\n";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
    let facts = comment_facts_from_analysis(source, &analysis).unwrap();
    let fact = facts.iter().find(|fact| fact.line == 4).unwrap();
    assert_eq!(source.get(fact.span.as_range()), Some(fact.text.as_str()));
    let diags = check_comment_continuation_from_analysis(source, &analysis);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].range.start_line, 4);
    for suffix in [
        "hold $script",
        r#"hold "\u0023 note \\\nputs hidden\n""#,
        "proc hold {value} {}\nhold {\n# note \\\nputs hidden\n}",
    ] {
        let changed = format!(
            "# tcl-lsp: stubs-begin\n# tcl-lsp: stub hold {{script:body}}\n# tcl-lsp: stubs-end\n{suffix}"
        );
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(&changed, "tcl8.6");
        assert!(
            check_comment_continuation_from_analysis(&changed, &analysis).is_empty(),
            "{suffix}"
        );
    }
}

#[test]
fn original_style_orchestrator_keeps_actual_normalised_image_and_independent_checks() {
    super::install_surfaces();
    // naming.core.original-comment-source-context
    // docs/design/analysis/name-resolution-proofs/core-original-comment-source-context.md
    let source = "hold-script {\r# café 😀 \\\nputs 😀\r}\r";
    let normalised = tcl_lexer::normalise_lone_cr(source);
    let analysis = original_comment_analysis(&normalised);
    let diags = style_diagnostics_from_analysis(
        source,
        DEFAULT_LINE_LENGTH,
        DEFAULT_LINE_ENDING,
        &no_disable(),
        &no_suppress(),
        None,
        &analysis,
    );
    let warning = diags
        .iter()
        .find(|diag| diag.code == DiagCode::W115)
        .unwrap();
    assert_eq!(warning.range.start_line, 1);
    assert_eq!(warning.range.end_line, 2);
    assert_eq!(warning.range.end_character, 7);
    assert!(diags.iter().any(|diag| diag.code == DiagCode::W118));
    let stale = style_diagnostics_from_analysis(
        &format!("{source} "),
        DEFAULT_LINE_LENGTH,
        DEFAULT_LINE_ENDING,
        &no_disable(),
        &no_suppress(),
        None,
        &analysis,
    );
    assert!(!stale.iter().any(|diag| diag.code == DiagCode::W115));
    assert!(stale.iter().any(|diag| diag.code == DiagCode::W118));
}
