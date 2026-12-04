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

//! Contracts for the public source completion provider.

use std::sync::Arc;
use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_dialect::model::SpecSurface;
use tcl_dialect::{BracedVarStyle, DialectProfile};
use tcl_ide_assist::completion::{CompletionEdit, CompletionItem, CompletionKind, completions};
use tcl_lexer::{LexerConfig, LineIndex};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::scoped::{ScopedCommand, ScopedCommandEnv};
use tcl_registry::{ArgRole, ArgValue, CommandRegistry, CommandSpec, SubCommand, SubSubCommand};

fn install_surfaces() {
    tcl_registry::testing::install!(
        &tcl_dialect_jim::PRE_SURFACE,
        &tcl_dialect_tcl::SURFACE,
        &tcl_dialect_jim::SURFACE,
    );
}

fn complete_at(source: &str, offset: usize, analysis: &AnalysisResult) -> Vec<CompletionItem> {
    let position = LineIndex::new(source).position_at_utf16(u32::try_from(offset).unwrap(), source);
    completions(
        source,
        position.line,
        position.character.get(),
        analysis,
        analysis.resolved_registry(),
        None,
        analysis.resolved_profile().unwrap(),
    )
}

fn complete(source: &str, dialect: &str) -> Vec<CompletionItem> {
    install_surfaces();
    let analysis = Analyser::new().analyse(source, dialect);
    complete_at(source, source.len(), &analysis)
}

fn assert_variable_edit(source: &str, expected: &str, start_char: u32, end_char: u32) {
    let items = complete(source, "tcl");
    let item = items
        .iter()
        .find(|item| item.insert_text == expected)
        .expect("a variable completion for the declared name");
    assert_eq!(item.kind, CompletionKind::Variable);
    assert_eq!(
        item.text_edit,
        Some(CompletionEdit {
            start_char,
            end_char,
            new_text: expected.to_owned(),
        })
    );
}

#[test]
fn dollar_trigger_at_eol_returns_partial() {
    assert_variable_edit("set alpha 1\nset x $", "$alpha", 6, 7);
}

#[test]
fn dollar_trigger_with_partial_name() {
    assert_variable_edit("set foobar 1\nset y $foo", "$foobar", 6, 10);
}

#[test]
fn brace_trigger_recognised() {
    assert_variable_edit("set base 1\nset y ${ba", "${base}", 6, 10);
}

#[test]
fn space_resets_trigger_context() {
    let items = complete("set abacus 1\nset $ ab", "tcl");
    assert!(
        items
            .iter()
            .all(|item| item.kind != CompletionKind::Variable)
    );
}

const SCOPED_OPS: &[SubCommand] = &[
    SubCommand {
        name: "delta",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "alphabet",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "beta",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "alpha",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: r"op\x41",
        ..SubCommand::DEFAULT
    },
];
const SCOPED_COMMAND: ScopedCommand = ScopedCommand {
    name: "café $[literal]",
    arity: tcl_registry::arity::Arity::any(),
    subcommands: SCOPED_OPS,
    allow_unknown_subcommands: false,
    detail: "",
    hover: None,
};
static SCOPED_ENV: ScopedCommandEnv = ScopedCommandEnv {
    name: "completion fixture",
    commands: &[SCOPED_COMMAND],
    include_sibling_definitions: false,
    allow_unknown_commands: false,
};
const NESTED: SubSubCommand = SubSubCommand {
    name: r"nested\u0041",
    ..SubSubCommand::DEFAULT
};
const VALUE: ArgValue = ArgValue {
    value: r"value\uD800",
    ..ArgValue::DEFAULT
};
static CATALOGUE: CommandSpec = CommandSpec {
    name: "completion_catalogue",
    surface: Some(SpecSurface::ALL_TCL),
    subcommands: &[
        SubCommand {
            name: SCOPED_OPS[4].name,
            ..SubCommand::DEFAULT
        },
        SubCommand {
            name: "choose",
            sub_subcommands: &[NESTED],
            ..SubCommand::DEFAULT
        },
        SubCommand {
            name: "literal",
            arg_values: &[(0, &[VALUE])],
            ..SubCommand::DEFAULT
        },
    ],
    ..CommandSpec::DEFAULT
};
static SCOPE: CommandSpec = CommandSpec {
    name: "completion_scope",
    surface: Some(SpecSurface::ALL_TCL),
    arg_roles: &[(0, ArgRole::Body)],
    body_scope: Some(&SCOPED_ENV),
    ..CommandSpec::DEFAULT
};

fn catalogue_completions(marked: &str) -> Vec<CompletionItem> {
    install_surfaces();
    let mut registry = CommandRegistry::build_default();
    registry.insert_static(&SCOPE);
    registry.insert_static(&CATALOGUE);
    let environment = tcl_registry::model::ingress::resolve_environment("tcl8.6");
    let config = LexerConfig::for_profile(Some(environment.analyser_profile()));
    let context = environment
        .default_context_registry()
        .with_command_store(Arc::new(registry));
    let profile = DialectProfile::plain_tcl();
    let input = ResolvedAnalysisInput::new(profile, profile, Arc::new(context), config);
    let (before, after) = marked.split_once("<|>").unwrap();
    let source = format!("{before}{after}");
    let analysis = Analyser::new()
        .with_resolved_input(input)
        .analyse(&source, profile.name);
    complete_at(&source, before.len(), &analysis)
}

fn scoped_ops(partial: &str) -> Vec<CompletionItem> {
    catalogue_completions(&format!(
        "completion_scope {{\n  {{{}}} {partial}<|>\n}}",
        SCOPED_COMMAND.name
    ))
}

fn labels(items: &[CompletionItem]) -> Vec<&str> {
    items.iter().map(|item| item.label.as_str()).collect()
}

#[test]
fn filter_candidates_prefix_path_keeps_input_order() {
    let items = scoped_ops("alpha");
    assert_eq!(labels(&items), ["alphabet", "alpha"]);
    assert!(items.iter().all(|item| item.filter_text.is_none()));
}

#[test]
fn filter_candidates_empty_partial_keeps_everything() {
    let items = scoped_ops("");
    assert_eq!(
        labels(&items),
        SCOPED_OPS.iter().map(|op| op.name).collect::<Vec<_>>()
    );
    assert!(items.iter().all(|item| item.filter_text.is_none()));
}

#[test]
fn filter_candidates_no_fallback_for_one_char_fragment() {
    assert!(scoped_ops("q").is_empty());
}

#[test]
fn filter_candidates_fuzzy_ranks_by_distance_then_name() {
    let source = "set abcdxy 1\nset zbcdef 1\nset ebcdef 1\nset qqqqqq 1\nputs $abcdef";
    let items = complete(source, "tcl");
    assert_eq!(labels(&items), ["$ebcdef", "$zbcdef", "$abcdxy"]);
    for (rank, item) in items.iter().enumerate() {
        assert_eq!(item.filter_text.as_deref(), Some("$abcdef"));
        assert_eq!(
            item.sort_text.as_deref(),
            Some(format!("F{rank:02}_{}", item.label).as_str())
        );
    }
}

#[test]
fn filter_candidates_fuzzy_cap_respected() {
    let source = "set aa 1; set ab 1; set ac 1; set ad 1; set ae 1; set af 1; set ag 1; set ah 1; set ai 1\nputs $az";
    let items = complete(source, "tcl");
    assert_eq!(
        labels(&items),
        ["$aa", "$ab", "$ac", "$ad", "$ae", "$af", "$ag", "$ah"]
    );
    assert!(
        items
            .iter()
            .all(|item| item.filter_text.as_deref() == Some("$az"))
    );
}

#[test]
fn filter_candidates_fuzzy_respects_distance_budget() {
    assert!(complete("set set 1\nset puts 1\nputs $xyzzy", "tcl").is_empty());
}

#[test]
fn usage_bucket_thresholds() {
    for (count, expected) in [
        (0, "B05_puts"),
        (1, "B04_puts"),
        (2, "B04_puts"),
        (3, "B03_puts"),
        (7, "B03_puts"),
        (8, "B02_puts"),
        (19, "B02_puts"),
        (20, "B01_puts"),
        (49, "B01_puts"),
        (50, "B00_puts"),
        (1000, "B00_puts"),
    ] {
        let source = format!("{}pu", "puts {}\n".repeat(count));
        let items = complete(&source, "tcl8.6");
        let item = items.iter().find(|item| item.label == "puts").unwrap();
        assert_eq!(item.sort_text.as_deref(), Some(expected), "{count} calls");
    }
}

#[test]
fn source_catalogue_insertions_encode_provider_data_before_packaging_labels() {
    let config = LexerConfig::for_dialect("tcl8.6");
    for (items, expected) in [
        (
            catalogue_completions("completion_scope {\n  café<|>\n}"),
            SCOPED_COMMAND.name,
        ),
        (scoped_ops("op"), SCOPED_OPS[4].name),
        (
            catalogue_completions("completion_catalogue op<|>"),
            SCOPED_OPS[4].name,
        ),
        (
            catalogue_completions("completion_catalogue choose nested<|>"),
            NESTED.name,
        ),
        (
            catalogue_completions("completion_catalogue literal value<|>"),
            VALUE.value,
        ),
    ] {
        let [item] = items.as_slice() else {
            panic!("expected one catalogue candidate for {expected:?}, got {items:?}");
        };
        assert_eq!(item.label, expected);
        assert_ne!(item.insert_text, expected);
        let edit = item.text_edit.as_ref().expect("catalogue replacement edit");
        assert_eq!(edit.new_text, item.insert_text);
        assert!(tcl_syntax::word_rules::lexical_unicode_source_word_matches(
            &edit.new_text,
            expected,
            config
        ));
    }
}

#[test]
fn configured_scalar_completion_projection_keeps_array_and_brace_boundaries() {
    install_surfaces();
    let profile = DialectProfile::plain_tcl();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
    for braced_var in [BracedVarStyle::FirstClose, BracedVarStyle::Tcl9Nesting] {
        let config = LexerConfig {
            braced_var,
            ..LexerConfig::default()
        };
        for (head, expected) in [
            ("${箱}", true),
            ("${a{b}c}", braced_var == BracedVarStyle::Tcl9Nesting),
            ("${a{b}", braced_var == BracedVarStyle::FirstClose),
            ("${x}suffix", false),
            ("$x-suffix", false),
            ("${x}[list suffix]", false),
            ("${x", false),
            ("$arr(k)", false),
            ("${arr(k)}", false),
            ("$arr($k)", false),
            ("$arr([list k])", false),
            (r"\${x}", false),
            ("$箱", false),
        ] {
            let source = format!(
                "oo::class create C {{method longMethod {{}} {{}}}}\n\
                 set x [C new]\nset {{箱}} [C new]\nset {{a{{b}}c}} [C new]\n\
                 set a\\{{b [C new]\nset arr(k) [C new]\nset k k\n{head} longMet"
            );
            let input = ResolvedAnalysisInput::new(profile, profile, Arc::clone(&context), config);
            let analysis = Analyser::new()
                .with_resolved_input(input)
                .analyse(&source, profile.name);
            let items = complete_at(&source, source.len(), &analysis);
            assert_eq!(
                items.iter().any(|item| item.label == "longMethod"),
                expected,
                "{braced_var:?} {head}: {items:?}"
            );
        }
    }
}

#[test]
fn colliding_display_labels_keep_distinct_edits() {
    let declarations = "set x 1\nset long-name 2\n";
    let plain = complete(&format!("{declarations}puts $x"), "tcl8.6");
    let braced = complete(&format!("{declarations}puts ${{x"), "tcl8.6");
    for (items, end_char, spelling) in [(&plain, 7, "$x"), (&braced, 8, "${x}")] {
        let item = items
            .iter()
            .find(|item| item.insert_text == spelling)
            .unwrap();
        assert_eq!(item.label, "$x");
        assert_eq!(
            item.text_edit,
            Some(CompletionEdit {
                start_char: 5,
                end_char,
                new_text: spelling.to_owned()
            })
        );
    }
    let items = complete(&format!("{declarations}puts $long_name"), "tcl8.6");
    let item = items
        .iter()
        .find(|item| item.insert_text == "${long-name}")
        .unwrap();
    assert_eq!(item.label, "$long-name");
    assert_eq!(item.filter_text.as_deref(), Some("$long_name"));
}

#[test]
fn original_array_reference_spelling_uses_executable_index_lineage() {
    for version in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let declarations = "set arr(first) 1\nset {arr($index)} 2\nset value $arr([unknown])\n";
        for (trigger, first, literal) in [
            ("$arr(", "$arr(first)", r"$arr(\$index)"),
            ("${arr(", "${arr(first)}", "${arr($index)}"),
        ] {
            let items = complete(&format!("{declarations}puts {trigger}"), version);
            assert!(
                items.iter().any(|item| item.insert_text == first),
                "{version}: {items:?}"
            );
            assert!(
                items.iter().any(|item| item.insert_text == literal),
                "{version}: {items:?}"
            );
            assert!(
                items.iter().all(|item| !matches!(
                    item.insert_text.as_str(),
                    "$arr($index)" | "$arr([unknown])"
                )),
                "{version}: {items:?}"
            );
        }
    }
}

#[test]
fn literal_variable_completion_refuses_numeric_escape_donation_and_roundtrips_unicode() {
    let source = "set {café🙂} 1\nset v\\uD800 2\nputs ${";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let items = complete(source, dialect);
        let item = items
            .iter()
            .find(|item| item.insert_text == "${café🙂}")
            .unwrap_or_else(|| panic!("{dialect}: {items:?}"));
        assert_eq!(
            item.text_edit,
            Some(CompletionEdit {
                start_char: 5,
                end_char: 7,
                new_text: "${café🙂}".to_owned()
            })
        );
        if dialect != "jim" {
            assert!(
                items.iter().all(|item| !item.insert_text.contains("D800")),
                "{dialect}: {items:?}"
            );
        }
    }
}
