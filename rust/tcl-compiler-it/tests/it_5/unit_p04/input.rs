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

//! Moved from `tcl-compiler/src/analyser/input.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;

use tcl_compiler::analyser::*;

use tcl_compiler::analyser::Analyser;

fn input() -> ResolvedAnalysisInput {
    let mut profile = tcl_registry::model::ingress::resolve_environment("tcl8.4")
        .unit_profile()
        .clone();
    profile.name = "tcl9.0";
    let profile = profile.intern();
    ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::context_for_profile(profile),
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
    )
}

fn advice_entry_points(
    input: &ResolvedAnalysisInput,
) -> Vec<tcl_compiler::analyser::AnalysisResult> {
    let source = "proc p {} {global x; puts $x}";
    let profile = input.analyser_profile();
    let commands = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        input.lexer_config(),
    );
    let analyser = || Analyser::new().with_resolved_input(input.clone());
    vec![
        analyser().analyse(source, profile.name),
        analyser().analyse_per_item(source, profile.name),
        analyser()
            .analyse_chunked(source, vec![commands.clone()], profile.name)
            .0,
        analyser().analyse_commands(source, &commands, profile.name, true),
    ]
}

#[test]
fn logical_declaration_advice_uses_actual_input_at_each_analysis_entry() {
    crate::install_surfaces();
    // naming.minifier.complete-logical-metadata
    // docs/design/analysis/name-resolution-proofs/minifier-complete-logical-metadata.md
    // naming.core.original-declaration-navigation
    // docs/design/analysis/name-resolution-proofs/core-original-declaration-navigation.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::context_for_profile(profile),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    assert!(input.has_logical_source_name_context());
    assert!(
        tcl_native_model::InvocationDialect::of_profile(profile)
            .authored_name_policy()
            .is_some()
    );
    for analysis in advice_entry_points(&input) {
        assert!(analysis.allows_retained_logical_declaration_advice());
        assert_eq!(analysis.resolved_input.as_ref(), Some(&input));
    }
    assert!(
        !tcl_compiler::analyser::AnalysisResult::default()
            .allows_retained_logical_declaration_advice()
    );
    for dialect in [
        "tcl8.4",
        "tcl8.5",
        "tcl8.6",
        "tcl9.0",
        "tcl9.1",
        "jim",
        "f5-irules",
    ] {
        let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
        let actual = ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_registry::model::ingress::context_for_profile(profile),
            tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        );
        for analysis in advice_entry_points(&actual) {
            assert!(!analysis.allows_lexical_declaration_advice(), "{dialect}");
            assert!(
                !analysis.allows_retained_logical_declaration_advice(),
                "{dialect}"
            );
        }
    }
    let native_profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let mixed = ResolvedAnalysisInput::new(
        profile,
        native_profile,
        input.context_registry(),
        input.lexer_config(),
    );
    assert!(
        advice_entry_points(&mixed)
            .iter()
            .all(|analysis| !analysis.allows_retained_logical_declaration_advice())
    );
}

#[test]
fn logical_declaration_advice_requires_its_retained_input_after_copying_metadata() {
    crate::install_surfaces();
    // naming.minifier.complete-logical-metadata
    // docs/design/analysis/name-resolution-proofs/minifier-complete-logical-metadata.md
    let source = "proc lexical {} {}; set ordinary 1";
    let logical = Analyser::new().analyse(source, "tcl");
    assert!(logical.allows_lexical_declaration_advice());
    assert!(logical.allows_retained_logical_declaration_advice());
    let mut missing = logical.clone();
    missing.resolved_input = None;
    assert!(!missing.allows_lexical_declaration_advice());
    assert!(!missing.allows_retained_logical_declaration_advice());
    for dialect in [
        "tcl8.4",
        "tcl8.5",
        "tcl8.6",
        "tcl9.0",
        "tcl9.1",
        "jim",
        "f5-irules",
    ] {
        let original = Analyser::new().analyse(source, dialect);
        let mut copied = logical.clone();
        copied.resolved_input = original.resolved_input;
        assert!(!copied.allows_lexical_declaration_advice(), "{dialect}");
        assert!(
            !copied.allows_retained_logical_declaration_advice(),
            "{dialect}"
        );
    }
}

#[test]
fn retained_input_survives_reuse_and_snapshot_restore() {
    crate::install_surfaces();
    let input = input();
    let mut analyser = Analyser::new().with_resolved_input(input.clone());
    analyser.analyse("proc p {} {return 1}", "presentation-only");
    let snapshot = analyser.snapshot();
    let mut restored = Analyser::new();
    restored.restore(snapshot);
    assert_eq!(restored.resolved_analysis_input(), input);
    let reused = restored.analyse("proc q {} {return 2}", "tcl9.0");
    assert_eq!(reused.body_lexer_config, Some(input.lexer_config()));
    assert_eq!(
        restored.profile.core_point,
        input.analyser_profile().core_point
    );
}
