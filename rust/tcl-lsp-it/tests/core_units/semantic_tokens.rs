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

use crate::token_host::full;
use tcl_ide_tokens::legend_token_types;
use tcl_ide_tokens::semantic_tokens::{TokenAnalysis, TokenHighlighter};
use tcl_registry::CommandRegistry;

fn source_shell_analysis(
    source: &str,
    profile: &'static tcl_dialect::DialectProfile,
    registry: tcl_registry::facts::FactView<'_>,
) -> tcl_diagnostics::analyser::AnalysisResult {
    let context = tcl_registry::model::context_for_profile(profile)
        .with_command_store(registry.snapshot().shared_registry());
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::new(context),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    tcl_diagnostics::analyser::Analyser::new()
        .with_resolved_input(input)
        .source_shell()
        .analyse(source, profile.name)
}

fn coarse(
    source: &str,
    profile: &'static tcl_dialect::DialectProfile,
    registry: tcl_registry::facts::FactView<'_>,
) -> tcl_ide_tokens::SemanticTokens {
    let shell = source_shell_analysis(source, profile, registry);
    TokenHighlighter::default().full(source, None, TokenAnalysis::Analysed(&shell))
}

fn tcl() -> &'static tcl_dialect::DialectProfile {
    tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()
}

fn release_reg(dialect: &str) -> CommandRegistry {
    CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
    )
}

/// The first-paint tier reads written words and the registry only. On
/// source whose colours need no analysis it must equal the analysed
/// result, so serving it first changes nothing the user sees. The cases
/// are release-invariant; run under Tcl 8.6.
#[test]
fn coarse_tokens_equal_analysed_tokens_on_plain_source() {
    super::install_surfaces();
    let registry = release_reg("tcl8.6");
    let sources = [
        "namespace eval ::bench {\n    variable counter 0\n}\n",
        "# a comment\nproc ::bench::step {a b} {\n    set v [expr {$a + $b}]\n    \
             set msg \"step = $v\"\n    if {$v > 10} {\n        # nested comment\n        \
             set v [expr {$v + 1}]\n    }\n    return $v\n}\n",
        "set s [string length abc] ;# inline comment\nputs -nonewline $s\n",
    ];
    for source in sources {
        assert_eq!(
            coarse(source, tcl(), registry.facts()).data,
            full(source, tcl(), registry.facts()).data,
            "{source}"
        );
    }
}

/// What the first-paint tier colours without any analysis: a class body's
/// members and their parameters, a parameter default, and a `switch` arm's
/// script. Release-invariant; run under Tcl 8.6.
#[test]
fn coarse_tokens_read_definition_bodies_and_case_arms_from_written_words() {
    super::install_surfaces();
    let registry = release_reg("tcl8.6");
    let source = "oo::class create Stack {\n    method push {x {n 1}} {\n        \
                      switch -exact -- $x {\n            a { puts one }\n        }\n    }\n}\n";
    let lines: Vec<&str> = source.lines().collect();
    let (mut line, mut column) = (0usize, 0usize);
    let mut kinds = std::collections::HashMap::new();
    for token in coarse(source, tcl(), registry.facts()).data.chunks(5) {
        if token[0] > 0 {
            line += token[0] as usize;
            column = token[1] as usize;
        } else {
            column += token[1] as usize;
        }
        let text = &lines[line][column..column + token[2] as usize];
        kinds.entry(text).or_insert(token[3]);
    }
    for (text, kind) in [
        ("method", "keyword"),
        ("x", "parameter"),
        ("n", "parameter"),
        ("1", "number"),
        ("switch", "keyword"),
        ("puts", "function"),
    ] {
        assert_eq!(
            kinds.get(text).copied(),
            legend_token_types()
                .iter()
                .position(|item| *item == kind)
                .map(|index| u32::try_from(index).unwrap()),
            "{text}"
        );
    }
}

fn assert_qualified_matches_bare_public(
    bare: &str,
    head: &str,
    qualified: &str,
    registry: &CommandRegistry,
) {
    let kinds = |source: &str| {
        full(source, tcl(), registry.facts())
            .data
            .chunks(5)
            .map(|row| row[3])
            .collect::<Vec<_>>()
    };
    let plain = kinds(bare);
    let qualified = kinds(&bare.replacen(head, qualified, 1));
    assert!(qualified.len() >= plain.len());
    assert_eq!(
        &qualified[qualified.len() - plain.len()..],
        plain.as_slice()
    );
}

/// The loop-variable-list scan is registry-driven,
/// so a `::`-qualified head classifies exactly like the bare one.
///
/// tclsh-proof (9.0.4): `::foreach {a b} {1 2} { puts $a }` and
/// `::dict for {k v} {a 1} { puts $v }` run identically to their bare forms —
/// `namespace which -command ::foreach` is `::foreach`.
#[test]
fn qualified_loop_headers_classify_like_the_bare_form() {
    super::install_surfaces();
    let r = CommandRegistry::build_default();
    for (bare, head, qualified) in [
        ("foreach {a b} {1 2} { puts $a }\n", "foreach", "::foreach"),
        ("lmap x {1 2} { expr {$x} }\n", "lmap", "::lmap"),
        ("dict for {k v} {a 1} { puts $v }\n", "dict", "::dict"),
        ("dict map {k v} {a 1} { set v }\n", "dict", "::dict"),
    ] {
        assert_qualified_matches_bare_public(bare, head, qualified, &r);
    }
}

#[test]
fn qualified_format_family_classifies_like_the_bare_form() {
    super::install_surfaces();
    let r = CommandRegistry::build_default();
    for (bare, head, qualified) in [
        ("format {%08x} 42\n", "format", "::format"),
        ("scan $s {%d %d} a b\n", "scan", "::scan"),
        ("binary format c3 {1 2 3}\n", "binary", "::binary"),
        ("binary scan $v c3 out\n", "binary", "::binary"),
        ("clock format $t -format {%Y-%m-%d}\n", "clock", "::clock"),
        ("clock scan $s -format {%Y}\n", "clock", "::clock"),
        ("regsub -all e $s {[&]} out\n", "regsub", "::regsub"),
    ] {
        assert_qualified_matches_bare_public(bare, head, qualified, &r);
    }
}

#[test]
fn qualified_grammar_commands_classify_like_the_bare_form() {
    super::install_surfaces();
    let r = CommandRegistry::build_default();
    for (bare, head, qualified) in [
        ("foreach {a b} {1 2} { puts $a }\n", "foreach", "::foreach"),
        ("lmap x $l { expr {$x} }\n", "lmap", "::lmap"),
        ("upvar 1 src local\n", "upvar", "::upvar"),
        ("upvar src local\n", "upvar", "::upvar"),
        ("global aa bb cc\n", "global", "::global"),
        ("variable x 1 y 2\n", "variable", "::variable"),
        (
            "oo::define C method m {args} { return $args }\n",
            "oo::define",
            "::oo::define",
        ),
        (
            "oo::objdefine $o method m {} { return }\n",
            "oo::objdefine",
            "::oo::objdefine",
        ),
        (
            "namespace upvar ::ns o1 l1 o2 l2\n",
            "namespace",
            "::namespace",
        ),
        ("dict update d k1 v1 k2 v2 { puts $v1 }\n", "dict", "::dict"),
    ] {
        assert_qualified_matches_bare_public(bare, head, qualified, &r);
    }
}

mod irules_document;

mod command_tokens;

mod command_roles;

mod argument_tokens;

mod format_subtokens;

mod regex_subtokens;

mod script_walk;

mod variable_name_roles;

mod full_and_range;

mod command_identity;

mod object_dispatch;

mod emission;

mod irules_overlay_tests;

#[test]
fn original_semantic_consumer_declines_missing_realm_without_nominal_recapture() {
    use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
    use tcl_ide_tokens::legend_token_modifiers;
    super::install_surfaces();
    let source = "set value 1; proc p {} {return $value}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let variable = u32::try_from(
        legend_token_types()
            .iter()
            .position(|kind| *kind == "variable")
            .unwrap(),
    )
    .unwrap();
    let declaration = 1
        << legend_token_modifiers()
            .iter()
            .position(|modifier| *modifier == "declaration")
            .unwrap();
    let entries =
        TokenHighlighter::default().full(source, None, TokenAnalysis::Analysed(&analysis));
    assert!(
        entries
            .data
            .chunks(5)
            .any(|entry| entry[3] == variable && entry[4] & declaration != 0)
    );
    let mut unowned = AnalysisResult::default();
    unowned.resolved_input = analysis.resolved_input.clone();
    unowned.body_lexer_config = analysis.body_lexer_config;
    unowned.all_procs.clone_from(&analysis.all_procs);
    unowned.all_variables.clone_from(&analysis.all_variables);
    assert!(unowned.retained_command_realm().is_none());
    assert_eq!(
        TokenHighlighter::default()
            .full(source, None, TokenAnalysis::Analysed(&unowned))
            .data,
        [] as [u32; 0]
    );
}

mod original_definition_vocabulary_tests;

mod original_procedure_topology_colour_tests;

mod original_variable_argument_geometry_colour_tests;

mod configured_semantic_receiver_tests;

mod original_comment_token_tests;

#[test]
fn original_readonly_worker_value_does_not_retag_variable_syntax_as_member_declaration() {
    use tcl_diagnostics::analyser::Analyser;
    use tcl_lexer::LineIndex;
    super::install_surfaces();
    let source = "oo::class create C {foreach item {left right} {method $item {} {return body}}}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let offset = u32::try_from(source.find("$item").unwrap()).unwrap();
    let position = LineIndex::new(source).position_at_utf16(offset, source);
    let method = u32::try_from(
        legend_token_types()
            .iter()
            .position(|kind| *kind == "method")
            .unwrap(),
    )
    .unwrap();
    let tokens = TokenHighlighter::default().full(source, None, TokenAnalysis::Analysed(&analysis));
    let (mut line, mut column) = (0, 0);
    for token in tokens.data.chunks(5) {
        if token[0] > 0 {
            line += token[0];
            column = token[1];
        } else {
            column += token[1];
        }
        assert!(
            !(line == position.line && column == position.character.get() && token[3] == method)
        );
    }
}

mod selected_source_token_tests;

mod original_counted_classes;

mod original_proc_role_tests;

mod receiver_source_tests;

mod original_source_schema_tests;

mod original_remaining_roles;
