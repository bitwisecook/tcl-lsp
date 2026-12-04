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
use tcl_compiler::analyser::{Analyser, AnalysisResult};
const IRULES_TOKENS: tcl_lsp_core::semantic_tokens::TokenHighlighter<'static> =
    tcl_lsp_core::semantic_tokens::TokenHighlighter::new(
        tcl_ide_f5::irules_tokens::IRULES_TOKEN_CONTRIBUTORS,
    );
use tcl_lsp_core::semantic_tokens::{
    SemanticTokens, full_with_cu_and_analysis, legend_token_modifiers,
};
fn token_kind(name: &str) -> u32 {
    u32::try_from(
        legend_token_types()
            .iter()
            .position(|item| *item == name)
            .unwrap(),
    )
    .unwrap()
}
fn modifier(name: &str) -> u32 {
    1 << legend_token_modifiers()
        .iter()
        .position(|item| *item == name)
        .unwrap()
}
fn decode_semantic(st: &SemanticTokens) -> Vec<(u32, u32, u32, u32, u32)> {
    let mut line = 0u32;
    let mut col = 0u32;
    let mut out = Vec::new();
    for c in st.data.chunks(5) {
        let (dl, dc, len, kind, mods) = (c[0], c[1], c[2], c[3], c[4]);
        if dl > 0 {
            line += dl;
            col = dc;
        } else {
            col += dc;
        }
        out.push((line, col, len, kind, mods));
    }
    out
}
fn colour_at(
    source: &str,
    analysis: &AnalysisResult,
    offset: usize,
    kind: &str,
    modifier: u32,
) -> bool {
    let profile = analysis.resolved_profile().unwrap();
    let tokens = decode_semantic(&IRULES_TOKENS.full_with_cu_and_analysis(
        source,
        profile,
        analysis.resolved_registry().unwrap(),
        None,
        Some(analysis),
    ));
    let position =
        tcl_lexer::LineIndex::new(source).position_at_utf16(u32::try_from(offset).unwrap(), source);
    tokens.iter().any(|&(line, column, _, actual, mods)| {
        line == position.line
            && column == position.character.get()
            && actual == token_kind(kind)
            && mods == modifier
    })
}

fn logical_role_input(
    context: std::sync::Arc<tcl_registry::model::ContextRegistry>,
) -> tcl_model::input::ResolvedAnalysisInput {
    let mut profile = tcl_catalogue::profile_for_dialect("f5-irules").clone();
    profile.name = "explicit-logical-source-role-colours";
    let profile = profile.intern();
    tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    )
}

#[test]
fn logical_source_role_colours_keep_actual_option_context_and_reserved_data() {
    super::super::install_surfaces();
    // naming.core.original-inlay-retained-context
    // docs/design/analysis/name-resolution-proofs/original-inlay-retained-context.md
    let driver =
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
    for (environment, expected) in [("tcl8.4", false), ("tcl9.1", true)] {
        let actual = tcl_registry::model::ingress::resolve_environment(environment)
            .default_context_registry();
        let input = logical_role_input(std::sync::Arc::new(
            actual.with_command_store(driver.commands().snapshot().shared_registry()),
        ));
        let source = "lsearch -stride 2 -regexp {a b} a+";
        let analysis = Analyser::new()
            .with_resolved_input(input)
            .analyse(source, "reporting-only");
        assert_eq!(
            colour_at(
                source,
                &analysis,
                source.find("-stride").unwrap(),
                "decorator",
                0
            ),
            expected,
            "{environment}"
        );
    }
    let input = logical_role_input(driver);
    for source in [
        "string equal -nocase -nocase -nocase",
        "string equal -length 3 -nocase -nocase",
        "interp alias {} compare {} string equal -nocase; compare -nocase -nocase",
    ] {
        let analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, "reporting-only");
        let tails = source
            .match_indices("-nocase")
            .map(|(offset, _)| offset)
            .collect::<Vec<_>>();
        for &offset in tails.iter().rev().take(2) {
            assert!(
                !colour_at(source, &analysis, offset, "decorator", 0),
                "{source}: {offset}"
            );
        }
        if source.starts_with("string equal -nocase") {
            assert!(colour_at(source, &analysis, tails[0], "decorator", 0));
        }
    }
}

#[test]
fn logical_source_role_colours_keep_effective_alias_operands_and_shadow_refusal() {
    super::super::install_surfaces();
    // naming.core.original-inlay-retained-context
    // docs/design/analysis/name-resolution-proofs/original-inlay-retained-context.md
    let input = logical_role_input(
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry(),
    );
    for (source, expected) in [
        ("string equal -nocase A a", true),
        (
            "interp alias {} compare {} string equal; compare -nocase A a",
            true,
        ),
        ("proc string args {}; string equal -nocase A a", false),
        ("string $operation -nocase A a", false),
    ] {
        let mut analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, "reporting-only");
        analysis.command_invocations.clear();
        analysis.all_procs.clear();
        assert_eq!(
            colour_at(
                source,
                &analysis,
                source.rfind("-nocase").unwrap(),
                "decorator",
                0
            ),
            expected,
            "{source}"
        );
    }
    let expanded_input = tcl_model::input::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        input.context_registry(),
        tcl_lexer::LexerConfig {
            expand_syntax: true,
            ..input.lexer_config()
        },
    );
    let source = "string equal {*}$arguments -nocase A a";
    let analysis = Analyser::new()
        .with_resolved_input(expanded_input)
        .analyse(source, "reporting-only");
    assert!(!colour_at(
        source,
        &analysis,
        source.find("-nocase").unwrap(),
        "decorator",
        0
    ));
}

#[test]
fn logical_format_colours_keep_actual_context_and_original_alias_geometry() {
    super::super::install_surfaces();
    // naming.core.original-inlay-retained-context
    // docs/design/analysis/name-resolution-proofs/original-inlay-retained-context.md
    let mut profile = tcl_catalogue::profile_for_dialect("f5-irules").clone();
    profile.name = "explicit-logical-format-colours";
    let profile = profile.intern();
    let driver =
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
    let source = "clock scan 2020 -format {%Y}";
    for (environment, expected) in [("tcl9.1", true), ("tcl8.4", false)] {
        let actual = tcl_registry::model::ingress::resolve_environment(environment)
            .default_context_registry();
        let context = std::sync::Arc::new(
            actual.with_command_store(driver.commands().snapshot().shared_registry()),
        );
        let input = tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            context.clone(),
            tcl_lexer::LexerConfig::for_profile(Some(profile)),
        );
        let mut analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, "presentation-only");
        assert_eq!(
            colour_at(source, &analysis, source.find('Y').unwrap(), "clockSpec", 0),
            expected,
            "{environment}"
        );
        analysis.resolved_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            std::sync::Arc::new(
                context.with_command_store(context.commands().snapshot().shared_registry()),
            ),
            input.lexer_config(),
        ));
        assert_eq!(
            full_with_cu_and_analysis(
                source,
                profile,
                context.commands().facts(),
                None,
                Some(&analysis)
            )
            .data,
            [] as [u32; 0]
        );
    }
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        driver,
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    );
    for (source, expected) in [
        ("proc p {} {format {%d} 7}", true),
        ("interp alias {} fmt {} format; fmt {%d} 7", true),
        ("interp alias {} fmt {} format {%d}; fmt 7", false),
        ("proc format args {}; format {%d} 7", false),
    ] {
        let analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, "presentation-only");
        assert_eq!(
            colour_at(
                source,
                &analysis,
                source.find("%d").unwrap() + 1,
                "formatSpec",
                0
            ),
            expected,
            "{source}"
        );
    }
}

#[test]
fn original_format_colours_keep_selected_availability_and_generation() {
    super::super::install_surfaces();
    // naming.core.original-inlay-retained-context
    // docs/design/analysis/name-resolution-proofs/original-inlay-retained-context.md
    let source = "clock scan 2020 -format {%Y}";
    let profile = tcl_catalogue::profile_for_dialect("tcl9.1");
    let driver =
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
    let offset = source.find("%Y").unwrap() + 1;
    for (environment, expected) in [("tcl9.1", true), ("tcl8.4", false)] {
        let actual = tcl_registry::model::ingress::resolve_environment(environment)
            .default_context_registry();
        let context = std::sync::Arc::new(
            actual.with_command_store(driver.commands().snapshot().shared_registry()),
        );
        let input = tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            context.clone(),
            tcl_lexer::LexerConfig::for_profile(Some(profile)),
        );
        let mut analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, profile.name);
        analysis.command_invocations.clear();
        analysis.all_procs.clear();
        assert_eq!(
            colour_at(source, &analysis, offset, "clockSpec", 0),
            expected,
            "{environment}"
        );
        analysis.resolved_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            std::sync::Arc::new(
                context.with_command_store(context.commands().snapshot().shared_registry()),
            ),
            input.lexer_config(),
        ));
        assert_eq!(
            full_with_cu_and_analysis(
                source,
                profile,
                context.commands().facts(),
                None,
                Some(&analysis)
            )
            .data,
            [] as [u32; 0]
        );
    }
}

#[test]
fn original_pattern_colours_keep_selected_availability_and_generation() {
    super::super::install_surfaces();
    // naming.core.original-pattern-retained-context
    // docs/design/analysis/name-resolution-proofs/original-pattern-retained-context.md
    let source = "lsearch -regexp -stride 2 {a b} {a+}";
    let profile = tcl_catalogue::profile_for_dialect("tcl9.1");
    let driver =
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
    let offset = source.find("a+").unwrap();
    for (environment, expected) in [("tcl9.1", true), ("tcl8.4", false)] {
        let actual = tcl_registry::model::ingress::resolve_environment(environment)
            .default_context_registry();
        let context = std::sync::Arc::new(
            actual.with_command_store(driver.commands().snapshot().shared_registry()),
        );
        let input = tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            context.clone(),
            tcl_lexer::LexerConfig::for_profile(Some(profile)),
        );
        let mut analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, "reporting-only");
        analysis.command_invocations.clear();
        analysis.all_procs.clear();
        assert_eq!(
            colour_at(source, &analysis, offset, "regexp", 0),
            expected,
            "{environment}"
        );
        assert_eq!(
            full_with_cu_and_analysis(
                &source.replace("a+", "b+"),
                profile,
                context.commands().facts(),
                None,
                Some(&analysis)
            )
            .data,
            [] as [u32; 0]
        );
        analysis.resolved_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            std::sync::Arc::new(
                context.with_command_store(context.commands().snapshot().shared_registry()),
            ),
            input.lexer_config(),
        ));
        assert_eq!(
            full_with_cu_and_analysis(
                source,
                profile,
                context.commands().facts(),
                None,
                Some(&analysis)
            )
            .data,
            [] as [u32; 0]
        );
    }
}

#[test]
fn original_pattern_colours_keep_alias_written_operands_and_captured_refusal() {
    super::super::install_surfaces();
    // naming.core.original-pattern-retained-context
    // docs/design/analysis/name-resolution-proofs/original-pattern-retained-context.md
    for (source, expected) in [
        (
            "interp alias {} search {} lsearch -regexp; search {a b} {a+}",
            true,
        ),
        (
            "interp alias {} search {} lsearch -regexp {a b} {a+}; search",
            false,
        ),
        ("lsearch $mode {a b} {a+}", false),
        ("lsearch {*}$arguments {a+}", false),
        ("proc lsearch args {}; lsearch -regexp {a b} {a+}", false),
    ] {
        let mut analysis = Analyser::new().analyse(source, "tcl9.1");
        analysis.command_invocations.clear();
        analysis.all_procs.clear();
        assert_eq!(
            colour_at(source, &analysis, source.find("a+").unwrap(), "regexp", 0),
            expected,
            "{source}"
        );
    }
}

#[test]
fn logical_pattern_colours_keep_actual_context_over_a_profiled_store() {
    super::super::install_surfaces();
    // naming.core.original-pattern-retained-context
    // docs/design/analysis/name-resolution-proofs/original-pattern-retained-context.md
    let source = "lsearch -regexp -stride 2 {a b} {a+}";
    let mut profile = tcl_catalogue::profile_for_dialect("f5-irules").clone();
    profile.name = "explicit-logical-pattern-colours";
    let profile = profile.intern();
    let driver =
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
    for (environment, expected) in [("tcl9.1", true), ("tcl8.4", false)] {
        let actual = tcl_registry::model::ingress::resolve_environment(environment)
            .default_context_registry();
        let context = std::sync::Arc::new(
            actual.with_command_store(driver.commands().snapshot().shared_registry()),
        );
        let input = tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            context.clone(),
            tcl_lexer::LexerConfig::for_profile(Some(profile)),
        );
        let mut analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, "reporting-only");
        assert!(analysis.allows_lexical_declaration_advice());
        analysis.command_invocations.clear();
        analysis.all_procs.clear();
        assert_eq!(
            colour_at(source, &analysis, source.find("a+").unwrap(), "regexp", 0),
            expected,
            "{environment}"
        );
        assert_eq!(
            full_with_cu_and_analysis(
                &source.replace("a+", "b+"),
                profile,
                context.commands().facts(),
                None,
                Some(&analysis)
            )
            .data,
            [] as [u32; 0]
        );
        analysis.resolved_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            std::sync::Arc::new(
                context.with_command_store(context.commands().snapshot().shared_registry()),
            ),
            input.lexer_config(),
        ));
        assert_eq!(
            full_with_cu_and_analysis(
                source,
                profile,
                context.commands().facts(),
                None,
                Some(&analysis)
            )
            .data,
            [] as [u32; 0]
        );
    }
}

#[test]
fn logical_pattern_colours_keep_nested_and_alias_original_operand_anchors() {
    super::super::install_surfaces();
    // naming.core.original-pattern-retained-context
    // docs/design/analysis/name-resolution-proofs/original-pattern-retained-context.md
    let mut profile = tcl_catalogue::profile_for_dialect("f5-irules").clone();
    profile.name = "explicit-logical-pattern-anchors";
    let profile = profile.intern();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    );
    for (source, expected) in [
        ("proc p {} {regexp {a+} $value}", true),
        (
            "interp alias {} search {} lsearch -regexp; search {a b} {a+}",
            true,
        ),
        (
            "interp alias {} search {} lsearch -regexp {a b} {a+}; search",
            false,
        ),
        ("lsearch $mode {a b} {a+}", false),
        ("proc lsearch args {}; lsearch -regexp {a b} {a+}", false),
    ] {
        let mut analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, "reporting-only");
        assert!(analysis.allows_lexical_declaration_advice());
        analysis.command_invocations.clear();
        analysis.all_procs.clear();
        assert_eq!(
            colour_at(source, &analysis, source.find("a+").unwrap(), "regexp", 0),
            expected,
            "{source}"
        );
    }
}

#[test]
fn original_semantic_command_qualifiers_use_decoded_source_geometry() {
    super::super::install_surfaces();
    // naming.core.original-command-head-colours
    // docs/design/analysis/name-resolution-proofs/original-command-head-colours.md
    for source in [r"::set marker 1", r"\u003a\u003aset marker 1"] {
        let mut analysis = Analyser::new().analyse(source, "tcl8.6");
        analysis.command_invocations.clear();
        analysis.global_scope.variables.clear();
        let tokens = decode_semantic(&full_with_cu_and_analysis(
            source,
            analysis.resolved_profile().unwrap(),
            analysis.resolved_registry().unwrap(),
            None,
            Some(&analysis),
        ));
        let tail = u32::try_from(source.find("set").unwrap()).unwrap();
        assert!(
            tokens.iter().any(|&(line, column, length, kind, _)| {
                line == 0 && column == 0 && length == tail && kind == token_kind("namespace")
            }),
            "{source}: {tokens:?}"
        );
        assert!(
            tokens.iter().any(|&(line, column, length, kind, _)| {
                line == 0 && column == tail && length == 3 && kind == token_kind("function")
            }),
            "{source}: {tokens:?}"
        );
    }
    let source = r"set\u0000::other marker 1";
    let mut analysis = Analyser::new().analyse(source, "tcl9.0");
    analysis.command_invocations.clear();
    let tokens = decode_semantic(&full_with_cu_and_analysis(
        source,
        analysis.resolved_profile().unwrap(),
        analysis.resolved_registry().unwrap(),
        None,
        Some(&analysis),
    ));
    assert!(
        !tokens
            .iter()
            .any(|&(_, _, _, kind, _)| kind == token_kind("namespace")),
        "{tokens:?}"
    );
    assert!(tokens.iter().any(|&(line, column, _, kind, _)| {
        line == 0 && column == 0 && kind == token_kind("function")
    }));
}

#[test]
fn original_semantic_method_roles_keep_canonical_worker_words() {
    super::super::install_surfaces();
    // naming.core.original-member-body-colours
    // docs/design/analysis/name-resolution-proofs/original-member-body-colours.md
    let source = "oo::class create C {method p {argument {optional 7}} {set local $argument; return $local}}";
    let mut analysis = Analyser::new().analyse(source, "tcl8.6");
    let class = analysis.original_class_declarations().next().unwrap();
    let member = class
        .metadata()
        .original_members
        .declarations()
        .next()
        .unwrap();
    assert!(member.parameters_word().is_some() && member.body_word().is_some());
    assert!(member.source_dialect().is_some());
    analysis.all_classes.clear();
    analysis.global_scope.classes.clear();
    analysis.command_invocations.clear();
    for name in ["argument", "optional"] {
        assert!(
            colour_at(
                source,
                &analysis,
                source.find(name).unwrap(),
                "parameter",
                modifier("declaration")
            ),
            "{name}"
        );
    }
    assert!(colour_at(
        source,
        &analysis,
        source.find("local").unwrap(),
        "variable",
        modifier("declaration")
    ));
    assert_eq!(
        full_with_cu_and_analysis(
            &format!("#{source}"),
            analysis.resolved_profile().unwrap(),
            analysis.resolved_registry().unwrap(),
            None,
            Some(&analysis)
        )
        .data,
        [] as [u32; 0]
    );
}

#[test]
fn original_semantic_source_roles_survive_reporting_map_erasure() {
    super::super::install_surfaces();
    // naming.core.original-command-source-schema
    // docs/design/analysis/name-resolution-proofs/original-command-source-schema.md
    let source = "set marker 1\nif {1} {set inside 2}\nproc p {a {b 5}} {return $a}\n";
    let mut analysis = Analyser::new().analyse(source, "tcl8.6");
    analysis.command_invocations.clear();
    analysis.all_procs.clear();
    analysis.global_scope.procs.clear();
    analysis.global_scope.variables.clear();
    for name in ["marker", "inside"] {
        assert!(
            colour_at(
                source,
                &analysis,
                source.find(name).unwrap(),
                "variable",
                modifier("declaration")
            ),
            "{name}"
        );
    }
    let params = source.find("{a {b 5}}").unwrap();
    assert!(colour_at(
        source,
        &analysis,
        params + 1,
        "parameter",
        modifier("declaration")
    ));
    assert!(colour_at(
        source,
        &analysis,
        params + 4,
        "parameter",
        modifier("declaration")
    ));
    assert_eq!(
        full_with_cu_and_analysis(
            &source.replace("marker", "absent"),
            analysis.resolved_profile().unwrap(),
            analysis.resolved_registry().unwrap(),
            None,
            Some(&analysis)
        )
        .data,
        [] as [u32; 0]
    );
}

#[test]
fn original_semantic_roles_decline_custom_and_deleted_command_cells() {
    super::super::install_surfaces();
    // naming.core.original-command-source-schema
    // docs/design/analysis/name-resolution-proofs/original-command-source-schema.md
    for source in [
        "proc set {name value} {return value}\nset marker 1\n",
        "rename set saved\nset marker 1\n",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        assert!(!colour_at(
            source,
            &analysis,
            source.find("marker").unwrap(),
            "variable",
            modifier("declaration")
        ));
    }
    let source = "set {*}{marker 1}\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    assert!(colour_at(
        source,
        &analysis,
        source.find("marker").unwrap(),
        "variable",
        modifier("declaration")
    ));
}

#[test]
fn original_semantic_source_grammar_and_hosted_object_roles_remain_independent() {
    super::super::install_surfaces();
    // naming.core.original-command-source-schema
    // docs/design/analysis/name-resolution-proofs/original-command-source-schema.md
    let source = "\u{feff}set marker 1\n";
    let profile = tcl_catalogue::environment_for_dialect("tcl9.0").analyser_profile();
    let context = tcl_registry::model::ingress::context_for_profile(profile);
    let analyse = |leading_bom| {
        let config = tcl_lexer::LexerConfig {
            leading_bom,
            ..tcl_lexer::LexerConfig::for_file_grammar(profile.grammar)
        };
        let input = tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            std::sync::Arc::clone(&context),
            config,
        );
        Analyser::new()
            .with_resolved_input(input)
            .analyse(source, profile.name)
    };
    assert!(colour_at(
        source,
        &analyse(tcl_lexer::LeadingBom::Skip),
        source.find("marker").unwrap(),
        "variable",
        modifier("declaration")
    ));
    assert!(!colour_at(
        source,
        &analyse(tcl_lexer::LeadingBom::Content),
        source.find("marker").unwrap(),
        "variable",
        modifier("declaration")
    ));
    let hosted = "when HTTP_REQUEST {pool safe; set target 1}\n";
    let analysis = Analyser::new().analyse(hosted, "f5-irules");
    assert!(colour_at(
        hosted,
        &analysis,
        hosted.find("safe").unwrap(),
        "object",
        0
    ));
    assert!(colour_at(
        hosted,
        &analysis,
        hosted.find("target").unwrap(),
        "variable",
        modifier("declaration")
    ));
    let shadow = "proc pool {name} {return $name}\nwhen HTTP_REQUEST {pool safe}\n";
    let custom = Analyser::new().analyse(shadow, "f5-irules");
    assert!(!colour_at(
        shadow,
        &custom,
        shadow.find("safe").unwrap(),
        "object",
        0
    ));
}

#[test]
fn original_expression_colours_require_actual_source_roles_and_lambda_parent_geometry() {
    super::super::install_surfaces();
    // naming.core.original-command-source-schema
    // docs/design/analysis/name-resolution-proofs/original-command-source-schema.md
    let data = "set data {1 + 2}\n";
    let analysis = Analyser::new().analyse(data, "tcl8.6");
    assert!(!colour_at(
        data,
        &analysis,
        data.find('+').unwrap(),
        "operator",
        0
    ));
    let expression = "expr {1 + 2}\n";
    let analysis = Analyser::new().analyse(expression, "tcl8.6");
    assert!(colour_at(
        expression,
        &analysis,
        expression.find('+').unwrap(),
        "operator",
        0
    ));
    let shadow = "proc expr {value} {return $value}\nexpr {1 + 2}\n";
    let analysis = Analyser::new().analyse(shadow, "tcl8.6");
    assert!(!colour_at(
        shadow,
        &analysis,
        shadow.find('+').unwrap(),
        "operator",
        0
    ));
    let lambda = "apply {x {return $x}} 1\n";
    let analysis = Analyser::new().analyse(lambda, "tcl8.6");
    assert!(colour_at(
        lambda,
        &analysis,
        lambda.find("{x").unwrap() + 1,
        "parameter",
        modifier("declaration")
    ));
    assert!(colour_at(
        lambda,
        &analysis,
        lambda.find("$x").unwrap(),
        "variable",
        0
    ));
}

#[test]
fn logical_list_roles_keep_complete_unicode_escaped_and_semicolon_fields() {
    super::super::install_surfaces();
    // naming.source.original-editor-body-structure
    // docs/design/analysis/name-resolution-proofs/original-editor-body-structure.md
    let input = logical_role_input(
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry(),
    );
    for (source, field, kind) in [
        ("proc p {é {lo\\u006eng 5} semi;colon} {}", "é", "parameter"),
        (
            "proc p {é {lo\\u006eng 5} semi;colon} {}",
            r"lo\u006eng",
            "parameter",
        ),
        ("proc p {semi;colon} {}", "semi;colon", "parameter"),
        ("foreach {é long} {} {}", "é", "variable"),
        (
            "apply {{é {lo\\u006eng 5}} {return $é $long}}",
            r"lo\u006eng",
            "parameter",
        ),
        (
            "after idle [list apply {{é {lo\\u006eng 5}} {return $é $long}} 5]",
            r"lo\u006eng",
            "parameter",
        ),
    ] {
        let analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, "reporting-only");
        assert!(
            colour_at(
                source,
                &analysis,
                source.find(field).unwrap(),
                kind,
                modifier("declaration")
            ),
            "{source}: {field}"
        );
    }
}

#[test]
fn logical_list_roles_decline_cooked_subranges_opaque_and_malformed_lambdas() {
    super::super::install_surfaces();
    // naming.source.original-editor-body-structure
    // docs/design/analysis/name-resolution-proofs/original-editor-body-structure.md
    let input = logical_role_input(
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry(),
    );
    for (source, field) in [
        (r"proc p {escaped\ name} {}", "escaped"),
        (r"proc p {\uD800} {}", r"\uD800"),
        (
            "apply {{argument} {return $argument} extra fourth}",
            "argument",
        ),
        ("apply $lambda argument", "argument"),
    ] {
        let analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, "reporting-only");
        assert!(
            !colour_at(
                source,
                &analysis,
                source.find(field).unwrap(),
                "parameter",
                modifier("declaration")
            ),
            "{source}"
        );
    }
    let source = "proc p {argument} {}";
    let mut analysis = Analyser::new()
        .with_resolved_input(input)
        .analyse(source, "reporting-only");
    analysis.body_lexer_config = Some(tcl_lexer::LexerConfig {
        list_parse: tcl_dialect::ListParse::Lenient,
        ..analysis.body_lexer_config.unwrap()
    });
    assert!(!colour_at(
        source,
        &analysis,
        source.find("argument").unwrap(),
        "parameter",
        modifier("declaration")
    ));
}

#[test]
fn logical_definer_class_context_uses_the_selected_installation_name_operand() {
    super::super::install_surfaces();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let mut registry = tcl_registry::CommandRegistry::build_default();
    let mut spec = registry.get("itcl::class").unwrap().clone();
    spec.name = "selected_class";
    spec.required_package = None;
    // No name role: the class name must come from the definer's own
    // installation operand.
    spec.arg_roles = &[(1, tcl_registry::ArgRole::Body)];
    registry.insert(spec);
    let context = std::sync::Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl9.1")
            .with_command_store(std::sync::Arc::new(registry)),
    );
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    );
    let source = "selected_class C {\nmethod m {} {}\nmethod run {} {\n${this} m\n}\n}";
    let analysis = Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(source, "report");
    let method = source.rfind(" m").unwrap() + 1;
    assert!(colour_at(source, &analysis, method, "method", 0));
    let dynamic = source.replace("selected_class C", "selected_class $name");
    let dynamic_analysis = Analyser::new()
        .with_resolved_input(input)
        .analyse(&dynamic, "report");
    assert!(!colour_at(
        &dynamic,
        &dynamic_analysis,
        dynamic.rfind(" m").unwrap() + 1,
        "method",
        0
    ));
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert_eq!(
        full_with_cu_and_analysis(
            source,
            profile,
            analysis.resolved_registry().unwrap(),
            None,
            Some(&missing),
        )
        .data,
        [] as [u32; 0]
    );
}

#[test]
fn produced_prefix_colours_keep_owned_deferred_roles_and_static_target_words() {
    super::super::install_surfaces();
    // naming.source.original-produced-command-prefix
    // docs/design/analysis/name-resolution-proofs/original-produced-command-prefix.md
    for logical in [false, true] {
        let context =
            tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
        let profile = if logical {
            tcl_dialect::DialectProfile::plain_tcl()
        } else {
            tcl_catalogue::profile_for_dialect("tcl9.1")
        };
        let input = tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            context,
            tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        );
        for (source, needle, kind, modifier) in [
            (
                "uplevel #0 [list upvar #0 originalName localName]",
                "localName",
                "variable",
                modifier("declaration"),
            ),
            (
                "after idle [list apply {{longname} {puts $longname}} 5]",
                "longname",
                "parameter",
                modifier("declaration"),
            ),
            // The body's own commands are unrecorded; an unrebound builtin
            // spelling there is coloured as it is at top level.
            (
                "after idle [list ::apply {{x} {puts $x}} 5]",
                "puts",
                "function",
                modifier("defaultLibrary"),
            ),
        ] {
            let analysis = Analyser::new()
                .with_resolved_input(input.clone())
                .analyse(source, profile.name);
            assert!(
                colour_at(
                    source,
                    &analysis,
                    source.find(needle).unwrap(),
                    kind,
                    modifier
                ),
                "logical={logical}: {source}"
            );
        }
        for source in [
            "set data [list apply {{longname} {puts $longname}} 5]",
            "proc list args {}; after idle [list apply {{longname} {puts $longname}} 5]",
            "proc apply args {}; after idle [list apply {{longname} {puts $longname}} 5]",
            "after idle [list $head {{longname} {puts $longname}} 5]",
        ] {
            let analysis = Analyser::new()
                .with_resolved_input(input.clone())
                .analyse(source, profile.name);
            assert!(
                !colour_at(
                    source,
                    &analysis,
                    source.find("longname").unwrap(),
                    "parameter",
                    modifier("declaration")
                ),
                "logical={logical}: {source}"
            );
        }
    }
}

#[test]
fn logical_source_role_colours_keep_nested_selectors_values_and_oo_members() {
    super::super::install_surfaces();
    // naming.core.original-inlay-retained-context
    // docs/design/analysis/name-resolution-proofs/original-inlay-retained-context.md
    let input = logical_role_input(
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry(),
    );
    for (source, needle, kind, modifier) in [
        (
            "namespace ensemble configure ::E -namespace",
            "configure",
            "keyword",
            modifier("defaultLibrary"),
        ),
        (
            "namespace ensemble configure ::E -namespace",
            "-namespace",
            "decorator",
            0,
        ),
        ("string is alnum abc", "alnum", "enumMember", 0),
        (
            "oo::define C method pick {arg} {return $arg}",
            "pick",
            "method",
            modifier("definition"),
        ),
        (
            "oo::class create C {method pick {arg} {return $arg}}",
            "pick",
            "method",
            modifier("definition"),
        ),
        (
            "switch $subject one {set local 1} default {set local 2}",
            "local",
            "variable",
            modifier("declaration"),
        ),
    ] {
        let analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, "reporting-only");
        assert!(
            colour_at(
                source,
                &analysis,
                source.find(needle).unwrap(),
                kind,
                modifier
            ),
            "{source}: {needle}"
        );
    }
}

#[test]
fn retained_head_colours_keep_the_selected_full_context_descriptor_traits() {
    super::super::install_surfaces();
    // naming.core.original-inlay-retained-context
    // docs/design/analysis/name-resolution-proofs/original-inlay-retained-context.md
    let modern = tcl_catalogue::profile_for_dialect("tcl9.1");
    let mut registry = tcl_registry::CommandRegistry::build_default().project_for_profile(modern);
    for (surface, traits) in [
        (
            tcl_dialect::model::SpecSurface::TCL84,
            tcl_registry::Traits::LANGUAGE_KEYWORD,
        ),
        (
            tcl_dialect::model::SpecSurface::TCL91,
            tcl_registry::Traits::OPERATOR_COMMAND,
        ),
    ] {
        registry.insert(tcl_registry::CommandSpec {
            name: "source-head-fixture",
            surface: Some(surface),
            traits,
            arity: tcl_registry::Arity::exact(0),
            ..tcl_registry::CommandSpec::DEFAULT
        });
    }
    assert!(
        registry
            .get("source-head-fixture")
            .unwrap()
            .traits
            .contains(tcl_registry::Traits::OPERATOR_COMMAND)
    );
    let registry = std::sync::Arc::new(registry);
    let mut profile = tcl_catalogue::profile_for_dialect("f5-irules").clone();
    profile.name = "explicit-logical-head-traits";
    let profile = profile.intern();
    for (environment, kind) in [("tcl8.4", "keyword"), ("tcl9.1", "operator")] {
        let actual = tcl_registry::model::ingress::resolve_environment(environment)
            .default_context_registry();
        let context = std::sync::Arc::new(actual.with_command_store(registry.clone()));
        let input = tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            context,
            tcl_lexer::LexerConfig::for_profile(Some(profile)),
        );
        let source = "source-head-fixture";
        let analysis = Analyser::new()
            .with_resolved_input(input)
            .analyse(source, "presentation-only");
        assert!(colour_at(source, &analysis, 0, kind, 0), "{environment}");
    }
}

#[test]
fn logical_qualified_head_colours_keep_original_decoded_boundaries() {
    super::super::install_surfaces();
    // naming.core.original-inlay-retained-context
    // docs/design/analysis/name-resolution-proofs/original-inlay-retained-context.md
    let mut profile = tcl_catalogue::profile_for_dialect("f5-irules").clone();
    profile.name = "explicit-logical-head-qualifiers";
    let profile = profile.intern();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    );
    for (source, tail) in [("::format {%d} 7", 2), (r"\u003a\u003aformat {%d} 7", 12)] {
        let analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, "presentation-only");
        assert!(
            colour_at(
                source,
                &analysis,
                0,
                "namespace",
                modifier("defaultLibrary")
            ),
            "{source}: {source:?}"
        );
        assert!(
            colour_at(
                source,
                &analysis,
                tail,
                "function",
                modifier("defaultLibrary")
            ),
            "{source}: {source:?}"
        );
    }
}

#[test]
fn refused_logical_head_schema_keeps_generic_colour_without_library_flags() {
    super::super::install_surfaces();
    // naming.core.original-inlay-retained-context
    // docs/design/analysis/name-resolution-proofs/original-inlay-retained-context.md
    let input = logical_role_input(
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry(),
    );
    for (source, head) in [
        ("proc string args {}; string equal A a", "string"),
        ("rename if {}; if 1 {}", "if"),
        ("unprovidedCommand argument", "unprovidedCommand"),
    ] {
        let analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, "reporting-only");
        let offset = source.rfind(head).unwrap();
        assert!(
            colour_at(source, &analysis, offset, "function", 0),
            "{source}"
        );
        assert!(
            !colour_at(source, &analysis, offset, "keyword", 0),
            "{source}"
        );
        assert!(
            !colour_at(
                source,
                &analysis,
                offset,
                "function",
                modifier("defaultLibrary")
            ),
            "{source}"
        );
    }
    let source = "unknown argument";
    let analysis = Analyser::new()
        .with_resolved_input(input)
        .analyse(source, "reporting-only");
    assert!(colour_at(
        source,
        &analysis,
        0,
        "function",
        modifier("defaultLibrary")
    ));
}
