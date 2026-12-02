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

use tcl_compiler::analyser::Analyser;
use tcl_lexer::LineIndex;
use tcl_lsp_core::refactor::{RefactorEdit, brace_expr, if_to_switch, switch_to_dict};

#[test]
fn original_source_rewrites_require_current_handler_and_distinct_permissions() {
    crate::install_surfaces();
    // Implementation contract: naming.refactor.original-source-rewrite-permissions
    // docs/design/analysis/name-resolution-proofs/refactor-original-source-rewrite-permissions.md
    let source = "expr 1 + 2";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let action = brace_expr(source, 0, &analysis).expect("selected original expr");
    assert_eq!(action.edits, [] as [RefactorEdit; 0]);
    assert!(
        action
            .disabled
            .unwrap()
            .starts_with("missing-expression-evaluation-equivalence:")
    );
    assert!(brace_expr("# displaced\nexpr 1 + 2", 0, &analysis).is_none());
    for name in ["expr", "if", "switch"] {
        let source = format!("proc {name} {{args}} {{}}; {name} 1");
        let cursor = u32::try_from(source.rfind(name).unwrap()).unwrap();
        let analysis = Analyser::new().analyse(&source, "tcl8.6");
        let index = LineIndex::new(&source);
        let action = match name {
            "expr" => brace_expr(&source, cursor, &analysis),
            "if" => if_to_switch(&source, cursor, &analysis, &index),
            "switch" => switch_to_dict(&source, cursor, &analysis, &index),
            _ => unreachable!(),
        };
        assert!(action.is_none(), "{name}");
    }
}

#[test]
fn source_rewrites_keep_actual_availability_and_command_horizons() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let mut registry = tcl_registry::CommandRegistry::build_default();
    registry.insert(tcl_registry::CommandSpec {
        surface: registry.get("dict").unwrap().surface,
        ..registry.get("expr").unwrap().clone()
    });
    let commands = registry.snapshot().shared_registry();
    let current = std::sync::Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .with_command_store(std::sync::Arc::clone(&commands)),
    );
    let older = std::sync::Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.4").with_command_store(commands),
    );
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let source = "interp alias {} evaluate {} expr; evaluate 1 + 2";
    let invocation_cursor = u32::try_from(source.rfind("evaluate").unwrap()).unwrap();
    let analyse = |source: &str, context| {
        let input =
            tcl_compiler::analyser::ResolvedAnalysisInput::new(profile, profile, context, config);
        Analyser::new()
            .with_resolved_input(input)
            .analyse(source, profile.name)
    };
    let analysis = analyse(source, std::sync::Arc::clone(&current));
    assert!(brace_expr(source, invocation_cursor, &analysis).is_some());
    assert!(brace_expr(source, invocation_cursor, &analyse(source, older)).is_none());

    let replaced = "proc expr args {}; expr 1 + 2";
    let cursor = u32::try_from(replaced.rfind("expr").unwrap()).unwrap();
    assert!(
        brace_expr(
            replaced,
            cursor,
            &analyse(replaced, std::sync::Arc::clone(&current))
        )
        .is_none()
    );
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    let mut foreign = analysis.clone();
    foreign.resolved_input = Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry(),
        config,
    ));
    let mut stale = analysis;
    stale.body_lexer_config.as_mut().unwrap().braced_var = tcl_dialect::BracedVarStyle::FirstClose;
    for unavailable in [missing, foreign, stale] {
        assert!(brace_expr(source, invocation_cursor, &unavailable).is_none());
    }
}

#[test]
fn logical_source_rewrite_keeps_captured_values_outside_written_clause_positions() {
    crate::install_surfaces();
    // naming.refactor.original-source-rewrite-permissions
    // docs/design/analysis/name-resolution-proofs/refactor-original-source-rewrite-permissions.md
    let plain = "interp alias {} evaluate {} expr\nevaluate 1 + 2";
    let analysis = Analyser::new().analyse(plain, "tcl");
    let cursor = u32::try_from(plain.rfind("evaluate").unwrap()).unwrap();
    assert!(brace_expr(plain, cursor, &analysis).is_some());
    let captured = "interp alias {} evaluate {} expr 1\nevaluate + 2";
    let analysis = Analyser::new().analyse(captured, "tcl");
    let cursor = u32::try_from(captured.rfind("evaluate").unwrap()).unwrap();
    assert!(brace_expr(captured, cursor, &analysis).is_none());
}

#[test]
fn original_dictionary_conversion_does_not_insert_into_an_existing_or_observed_cell() {
    crate::install_surfaces();
    // Implementation contract: naming.refactor.original-source-rewrite-permissions
    // docs/design/analysis/name-resolution-proofs/refactor-original-source-rewrite-permissions.md
    for prefix in [
        "set result_map kept; ",
        "set result_map kept; trace add variable result_map read observer; ",
    ] {
        let source =
            format!("{prefix}switch -exact -- $subject {{A {{return first}} B {{return second}}}}");
        let cursor = u32::try_from(source.find("switch").unwrap()).unwrap();
        let analysis = Analyser::new().analyse(&source, "tcl8.6");
        if let Some(action) = switch_to_dict(
            &source,
            cursor,
            &analysis,
            &tcl_lexer::LineIndex::new(&source),
        ) {
            assert_eq!(action.edits, [] as [RefactorEdit; 0]);
            assert!(
                action
                    .disabled
                    .unwrap()
                    .starts_with("missing-fresh-store-and-insertion:")
            );
        }
    }
}
