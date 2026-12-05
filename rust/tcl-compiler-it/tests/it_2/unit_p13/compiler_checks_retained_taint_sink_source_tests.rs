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

//! Moved from `tcl-compiler/src/compiler_checks.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::compilation_unit::{CompilationUnit, UnitBuildOptions};
use tcl_core_types::DiagCode;
use tcl_diagnostics::compiler_checks::*;
use tcl_model::input::ResolvedAnalysisInput;

#[test]
fn taint_sink_retains_original_invocation_independently_of_report_labels() {
    crate::install_surfaces();
    let environment = tcl_registry::model::resolve_known_environment("tcl8.6").unwrap();
    let profile = environment.analyser_profile();
    let context = environment.default_context_registry();
    let config = tcl_lexer::LexerConfig::from_grammar(environment.grammar());
    let input =
        ResolvedAnalysisInput::new(profile, environment.unit_profile(), context.clone(), config);
    for source in [
        "set value [gets stdin]; puts $value",
        "proc p {} {set value [gets stdin]; puts $value}",
    ] {
        let cu = CompilationUnit::build_with_analysis_input(
            source,
            UnitBuildOptions {
                registry: context.commands().facts(),
                defer_top_level: false,
                config,
                dialect: Some(environment.unit_profile()),
                external_call_sites: None,
                declared_commands: None,
            },
            None,
            &input,
        );
        let diagnostic = run_all_checks(
            &cu,
            context.commands().facts(),
            Some(environment.unit_profile()),
        )
        .into_iter()
        .find(|diagnostic| diagnostic.code == DiagCode::T101)
        .expect("the original output sink warning");
        let tcl_diagnostics::compiler_checks::CheckPayload::Taint(subject) =
            &diagnostic.evidence.payload
        else {
            panic!("T101 carries a taint payload");
        };
        let sink = subject
            .source_sink()
            .expect("actual original sink invocation")
            .clone();
        assert!(sink.matches_original_words(sink.original_words(), &input));
        let head = sink.original_words().first().unwrap();
        assert_eq!(
            tcl_syntax::word_rules::original_static_word_unicode_value(head).as_deref(),
            Some(b"puts".as_slice())
        );
        let foreign = ResolvedAnalysisInput::new(
            profile,
            environment.unit_profile(),
            tcl_registry::model::resolve_known_environment("tcl8.4")
                .unwrap()
                .default_context_registry(),
            config,
        );
        assert!(!sink.matches_original_words(sink.original_words(), &foreign));
        let other_source = "puts $other";
        let other = tcl_lexer::native_script_words_in(
            tcl_lexer::SourceImage::document(other_source),
            tcl_lexer::Span::new(0, u32::try_from(other_source.len()).unwrap()),
            config,
        )
        .unwrap();
        assert!(!sink.matches_original_words(&other.commands[0].words, &input));
    }
}
