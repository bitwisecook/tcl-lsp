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

#[test]
fn direct_source_options_cannot_fill_missing_live_policy_from_authoring() {
    use tcl_compiler::command_binding::{SourceAnalysisOptions, SourceCommandBindings};
    use tcl_dialect::model::{DialectPoint, Release};
    use tcl_native_model::InvocationDialect;
    crate::install_surfaces();
    let logical = DialectProfile::find("f5-irules").unwrap();
    let physical = DialectPoint::canonical(Release::TCL_9_1);
    let mut entry = policy_entry(logical, physical);
    let config = LexerConfig {
        strict_quoting: true,
        base_line: 12,
        base_col: 4,
        leading_bom: tcl_lexer::LeadingBom::Skip,
        ..LexerConfig::from_grammar(DialectProfile::find("tcl8.6").unwrap().grammar)
    };
    let registry = CommandRegistry::build_default();
    let retained_policy = |entry: &tcl_runtime_api::NativeCompilationEntry| {
        let options = SourceAnalysisOptions {
            native_entry: Some(entry),
            invocation_dialect: Some(InvocationDialect::of_point(physical)),
            ..SourceAnalysisOptions::default()
        };
        assert_eq!(options.native_lexer_config(config), config);
        assert_eq!(
            options.native_compiler_dialect().unwrap().core_point,
            Some(physical)
        );
        SourceCommandBindings::analyse_with_options("set x 1", config, registry.facts(), options)
            .invocation_at_source("set", 0)
            .variable_context
            .invocation_dialect
    };
    let policy = retained_policy(&entry).expect("retained logical policy");
    let expected = InvocationDialect::of_profile(logical);
    assert_eq!(policy.numbers, expected.numbers);
    assert_eq!(policy.characters, expected.characters);
    assert_eq!(policy.upvar_level_presence, expected.upvar_level_presence);
    assert_eq!(
        policy.lexer_grammar,
        config.grammar_over(expected.lexer_grammar)
    );
    entry.invocation_policy = None;
    assert!(retained_policy(&entry).is_none());
    let mut measured = config.grammar_over(expected.lexer_grammar);
    measured.var_syntax = InvocationDialect::of_point(DialectPoint::canonical(Release::JIM_0_84))
        .lexer_grammar
        .var_syntax;
    entry.lexer_grammar = Some(measured);
    let measured_options = SourceAnalysisOptions {
        native_entry: Some(&entry),
        invocation_dialect: Some(expected),
        ..SourceAnalysisOptions::default()
    };
    assert!(measured_options.logical_invocation_dialect().is_none());
    assert_eq!(
        measured_options.native_lexer_config(config),
        config.with_grammar(measured)
    );
    let positioned = LexerConfig {
        base_offset: 37,
        ..config
    };
    assert_eq!(
        BytecodeCompileService::native_entry_config(positioned, Some(&entry)),
        positioned.with_grammar(measured)
    );
}
