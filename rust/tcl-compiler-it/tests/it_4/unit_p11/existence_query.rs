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

//! Moved from `tcl-compiler/src/existence_query.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;

fn query_tokens_from_source(
    engine: &str,
    source: &str,
    command: &str,
    unknown_entry: bool,
    root_f_missing: Option<bool>,
) -> (
    tcl_compiler::command_binding::ir::CommandTokens,
    std::sync::Arc<tcl_registry::CommandRegistry>,
) {
    let registry = tcl_registry::model::ingress::static_context_for(engine)
        .commands()
        .clone();
    let dialect = tcl_native_model::InvocationDialect::of_point(
        tcl_dialect::model::DialectPoint::of_dialect_name(Some(engine)).unwrap(),
    );
    let config = tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar);
    let options = tcl_compiler::command_binding::SourceAnalysisOptions {
        invocation_dialect: Some(dialect),
        native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
        unknown_entry,
        ..Default::default()
    };
    assert!(options.native_entry.is_none() && options.source_point_entry.is_none());
    let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        options,
    );
    if let Some(missing) = root_f_missing {
        let end = u32::try_from(source.rfind("list").unwrap()).unwrap();
        let lookup = bindings
            .invocation_at_source("list", end)
            .lookup_command_word("f");
        assert!(!lookup.unknown, "{engine}: {source}");
        assert_eq!(lookup.may_be_absent, missing, "{engine}: {source}");
        assert_eq!(
            lookup.proved_execution_target().is_none(),
            missing,
            "{engine}: {source}"
        );
    }
    let offset = u32::try_from(source.rfind(command).unwrap()).unwrap();
    let segment =
        tcl_source::segment::segment_commands_with_offset_and_config(command, offset, config)
            .remove(0);
    let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        config,
        &segment,
    );
    bindings.stamp_original_tokens(&mut tokens);
    (tokens, registry)
}

#[test]
fn after_load_queries_keep_model_selection_separate_from_total_completion() {
    crate::install_surfaces();
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        for command in ["info exists u", "array exists u"] {
            for source in [
                format!("proc f {{}} {{{command}}}; list"),
                format!("proc outer {{}} {{proc f {{}} {{{command}}}}}; outer; f; list"),
            ] {
                let (tokens, _registry) =
                    query_tokens_from_source(engine, &source, command, false, Some(false));
                let binding = tokens.source_binding().unwrap();
                assert_eq!(
                    binding.runtime_reachability(),
                    tcl_compiler::command_binding::SourceRuntimeReachability::Reached
                );
                assert!(binding.proved_execution_target().is_some());
                assert!(!binding.original_invocation_completes_normally(&tokens));
            }
            let source = format!("proc f {{}} {{{command}}}; list");
            let (tokens, _registry) =
                query_tokens_from_source(engine, &source, command, true, None);
            let binding = tokens.source_binding().unwrap();
            assert_eq!(
                binding.runtime_reachability(),
                tcl_compiler::command_binding::SourceRuntimeReachability::Unknown
            );
            assert!(binding.proved_execution_target().is_none());
            assert!(!binding.original_invocation_completes_normally(&tokens));
        }
    }
}
