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

fn analyse(source: &str, dialect: &str) -> AnalysisResult {
    Analyser::new().analyse(source, dialect)
}

fn lexical_profile() -> &'static tcl_dialect::DialectProfile {
    let mut profile = crate::profile_for_dialect("f5-irules").clone();
    profile.name = "explicit-lexical-authoring";
    profile.intern()
}

#[test]
fn lexical_head_value_checks_whole_image_config_and_tokens() {
    // Implementation contract: naming.minifier.complete-lexical-head
    // docs/design/analysis/name-resolution-proofs/minifier-complete-lexical-head.md
    let source = "if {1} {puts payload}\n";
    let config = LexerConfig::for_profile(Some(lexical_profile()));
    let plan = super::super::lexical_script_words(source, config).unwrap();
    let tokens = tcl_lexer::Lexer::with_config(source, config)
        .tokenise_all()
        .unwrap();
    let commands = super::super::parse_commands(source, &tokens, config);
    let head = &commands[0][0];
    let word = &plan.commands[0].words[0];
    let sm = tcl_lexer::SourceMap::new(source);
    assert_eq!(
        super::super::lexical_head_value(&sm, head, word, config).as_deref(),
        Some("if")
    );
    let foreign_source = "if {1} {puts another}\n";
    let foreign = super::super::lexical_script_words(foreign_source, config).unwrap();
    assert!(
        super::super::lexical_head_value(&sm, head, &foreign.commands[0].words[0], config)
            .is_none()
    );
    let mut foreign_config = config;
    foreign_config.strict_quoting = !config.strict_quoting;
    assert!(super::super::lexical_head_value(&sm, head, word, foreign_config).is_none());
    assert!(super::super::lexical_head_value(&sm, &commands[0][1], word, config).is_none());
}

#[test]
fn lexical_head_value_keeps_expansion_and_opaque_units_unavailable() {
    // Implementation contract: naming.minifier.complete-lexical-head
    // docs/design/analysis/name-resolution-proofs/minifier-complete-lexical-head.md
    let mut config = LexerConfig::for_profile(Some(lexical_profile()));
    config.expand_syntax = true;
    for source in [
        "{*}{if} {1} {puts payload}\n",
        r"i\uD800 {1} {puts payload}",
        "é {1} {puts payload}\n",
    ] {
        let plan = super::super::lexical_script_words(source, config).unwrap();
        let tokens = tcl_lexer::Lexer::with_config(source, config)
            .tokenise_all()
            .unwrap();
        let commands = super::super::parse_commands(source, &tokens, config);
        let sm = tcl_lexer::SourceMap::new(source);
        assert!(
            super::super::lexical_head_value(
                &sm,
                &commands[0][0],
                &plan.commands[0].words[0],
                config
            )
            .is_none(),
            "{source}"
        );
    }
    let source = "{*} {1} {puts payload}\n";
    config.expand_syntax = false;
    let plan = super::super::lexical_script_words(source, config).unwrap();
    let tokens = tcl_lexer::Lexer::with_config(source, config)
        .tokenise_all()
        .unwrap();
    let commands = super::super::parse_commands(source, &tokens, config);
    let sm = tcl_lexer::SourceMap::new(source);
    assert_eq!(
        super::super::lexical_head_value(&sm, &commands[0][0], &plan.commands[0].words[0], config)
            .as_deref(),
        Some("*")
    );
}

fn with_lexical_metadata<T>(
    source: &str,
    project: impl FnOnce(super::super::MinifyEnv<'_>) -> T,
) -> T {
    let registry = CommandRegistry::build_default();
    let analysis = analysis_for_profile(source, lexical_profile(), &registry);
    let input = analysis.resolved_input.as_ref().unwrap();
    let context = input.context_registry();
    project(super::super::MinifyEnv {
        original_source: source,
        analysis: &analysis,
        input,
        dialect: input.unit_profile(),
        config: input.lexer_config(),
        registry: context.commands(),
        context: &context,
        identities: analysis.retained_command_realm().unwrap(),
    })
}
