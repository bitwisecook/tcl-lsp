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

//! Moved from `tcl-compiler/src/command_binding/frozen_arguments.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::*;
use tcl_registry::native_compilation::NativeCompilationContext;
use tcl_registry::native_compilation::NativeCompilationMode;
use tcl_registry::native_compilation::NativeCompilationSelection;
//
//
//
//

use tcl_compiler::registry_invocation::InvocationWordOrigin as Origin;
use tcl_source::words::WordExpr;

fn analyse(source: &str) -> SourceCommandBindings {
    let profile = tcl_dialect::DialectProfile::find("tcl9.1").unwrap();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry.facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: NativeCompilationContext {
                mode: NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    )
}

#[test]
fn expansion_dispatch_does_not_change_original_compiler_shape() {
    crate::install_surfaces();
    let source = "set words {x VALUE}; set {*}$words; set y $x";
    let bindings = analyse(source);
    let offset = u32::try_from(source.find("set {*}").unwrap()).unwrap();
    let binding = bindings.invocation_at_source("set", offset);
    assert_eq!(
        binding.native_compilation_admission_selection(),
        NativeCompilationSelection::Generic
    );
    assert!(binding.proved_handler_target().is_some());
    let last = u32::try_from(source.rfind("set").unwrap()).unwrap();
    assert_eq!(
        bindings
            .invocation_at_source("set", last)
            .evaluated_written_argument_value(1),
        Some("VALUE")
    );
}

#[test]
fn known_written_expansion_flattens_before_later_argument_mutation() {
    crate::install_surfaces();
    let source = "set words {a before}; list {*}$words [set words {b after}]";
    let bindings = analyse(source);
    let offset = u32::try_from(source.find("list").unwrap()).unwrap();
    let binding = bindings.invocation_at_source("list", offset);
    assert!(binding.proved_handler_target().is_some(), "{binding:#?}");
    let map = tcl_lexer::SourceMap::new(source);
    let config = tcl_lexer::LexerConfig::from_grammar(
        tcl_dialect::DialectProfile::find("tcl9.1").unwrap().grammar,
    );
    let segment = tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
        .into_iter()
        .find(|segment| segment.span.start() == offset)
        .unwrap();
    let mut tokens =
        tcl_compiler::command_binding::ir::CommandTokens::from_segmented(&map, config, &segment);
    bindings.stamp_original_tokens(&mut tokens);
    let effective = tcl_compiler::registry_invocation::effective_command_words(&tokens).unwrap();
    assert_eq!(
        effective.origins[1],
        Origin::ExpandedElement {
            written: 1,
            element: 0
        }
    );
    assert_eq!(
        effective.origins[2],
        Origin::ExpandedElement {
            written: 1,
            element: 1
        }
    );
    assert!(matches!(effective.words[1], WordExpr::Opaque { .. }));
}

#[test]
fn malformed_expansion_stops_later_substitutions() {
    crate::install_surfaces();
    let source = "set words \\{; catch {list {*}$words [set after YES]}; info exists after";
    let bindings = analyse(source);
    let offset = u32::try_from(source.find("info exists").unwrap()).unwrap();
    let binding = bindings.invocation_at_source("info", offset);
    assert!(binding.proved_handler_target().is_some());
}

#[test]
fn frozen_native_argv_keeps_opaque_units_and_expansion_ordinals() {
    crate::install_surfaces();
    // Implementation contract: naming.source.readonly-original-operand-projections (docs/design/analysis/name-resolution-proofs/readonly-original-operand-projections.md).
    let dialects = tcl_dialect::TclVersion::ALL
        .into_iter()
        .map(tcl_native_model::InvocationDialect::for_version)
        .chain([tcl_native_model::InvocationDialect::of_point(
            tcl_dialect::model::DialectPoint::of_dialect_name(Some("jim")).unwrap(),
        )]);
    for dialect in dialects {
        let config = tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar);
        let registry = tcl_registry::CommandRegistry::build_default();
        let source = r"list p\uD800 p\u0000tail";
        let options = SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            native_compilation: NativeCompilationContext {
                mode: NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        };
        let bindings =
            SourceCommandBindings::analyse_with_options(source, config, registry.facts(), options);
        let segment =
            tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
                .remove(0);
        let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
            &tcl_lexer::SourceMap::new(source),
            config,
            &segment,
        );
        bindings.stamp_original_tokens(&mut tokens);
        for _written in 1..=2 {}
        if !config.expand_syntax {
            continue;
        }
        let source = r"list {*}[list p\uD800 p\u0000tail]";
        let bindings =
            SourceCommandBindings::analyse_with_options(source, config, registry.facts(), options);
        let segment =
            tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
                .remove(0);
        let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
            &tcl_lexer::SourceMap::new(source),
            config,
            &segment,
        );
        bindings.stamp_original_tokens(&mut tokens);
        let binding = bindings.invocation_at_source("list", 0);
        let parent = binding
            .original_written_name_input(&tokens, 1)
            .expect("original expansion parent");
        let children = parent.original_list_elements().unwrap();
        let effective =
            tcl_compiler::registry_invocation::effective_command_words(&tokens).unwrap();
        assert_eq!(
            &effective.origins[1..],
            &[
                Origin::ExpandedElement {
                    written: 1,
                    element: 0
                },
                Origin::ExpandedElement {
                    written: 1,
                    element: 1
                },
            ]
        );
        let words = tcl_compiler::registry_invocation::frozen_argument_words(&tokens, &effective);
        assert_eq!(words[0].literal_bytes(), Some(children[0].bytes()));
        assert_eq!(words[1].literal_bytes(), Some(children[1].bytes()));
        assert!(
            children
                .iter()
                .all(|input| input.original_word_key().is_none())
        );
    }
}
