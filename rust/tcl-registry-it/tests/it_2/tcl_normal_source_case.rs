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

use tcl_registry::InvocationWord::{Dynamic, Expanded, Literal};
use tcl_registry::NativeWordSelection;
use tcl_registry::normal_source_case::*;

#[test]
fn normal_case_source_layout_keeps_native_compiler_decline_and_error_residuals() {
    use tcl_registry::native_compilation::{
        NativeCompilationContext, NativeCompilationFrame, NativeCompilationMode,
        NativeCompilationSelection,
    };
    super::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    for version in [
        tcl_dialect::TclVersion::V8_5,
        tcl_dialect::TclVersion::V8_6,
        tcl_dialect::TclVersion::V9_0,
        tcl_dialect::TclVersion::V9_1,
    ] {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        let arguments = [
            Literal("-glob"),
            Dynamic,
            Literal("a* {break} default {break}"),
        ];
        let words = tcl_registry::InvocationWords::structured(Literal("switch"), &arguments)
            .with_dialect(dialect);
        let selected = registry
            .resolve_structured_invocation(words, dialect.authoring_query())
            .resolved()
            .unwrap();
        let config = tcl_lexer::LexerConfig::from_grammar(
            tcl_dialect::DialectProfile::find(version.dialect_profile_name())
                .unwrap()
                .grammar,
        );
        let shape = case_layout_on_normal_source_continuation(
            &selected,
            tcl_syntax::word_rules::WordValueRules::from_config(&config),
        )
        .expect("same original subject and clause list on continuation");
        assert_eq!(shape.invocation().subject_index, Some(1));
        assert_eq!(shape.invocation().clause_list_index, Some(2));
        assert_eq!(shape.possible_bodies().bodies.len(), 2);
        assert!(shape.possible_bodies().selection_unknown);
        assert!(!shape.possible_bodies().no_match_possible);
        assert!(!selected.facts().arg_roles_complete);
        let spec = registry
            .native_compilation_for_registration("switch", dialect)
            .unwrap();
        let source = tcl_lexer::SourceImage::native(
            b"switch -glob $x {a* {break} default {break}}".as_slice(),
        );
        let parsed = tcl_lexer::native_script_words_in(
            source.clone(),
            tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
        )
        .unwrap();
        let original = tcl_registry::native_compiler_words::NativeCompilerWords::capture(
            &parsed.commands[0].words,
            tcl_syntax::native_string::NativeStringProtocol::C(version),
        )
        .unwrap();
        assert_eq!(
            spec.select_native_words(
                &original,
                1,
                Some(dialect),
                NativeCompilationContext {
                    mode: NativeCompilationMode::BytecodeObject,
                    frame: NativeCompilationFrame::ProcedureCode,
                    ..NativeCompilationContext::default()
                },
            ),
            NativeCompilationSelection::Generic,
        );
    }
}

#[test]
fn logical_case_layout_requires_unversioned_source_and_the_same_bounded_shape() {
    use tcl_registry::InvocationWord::{Dynamic, Literal};
    super::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let dialect =
        tcl_native_model::InvocationDialect::of_profile(tcl_dialect::DialectProfile::plain_tcl());
    let config =
        tcl_lexer::LexerConfig::for_profile(Some(tcl_dialect::DialectProfile::plain_tcl()));
    let values = tcl_syntax::word_rules::WordValueRules::from_config(&config);
    let arguments = [
        Literal("-glob"),
        Dynamic,
        Literal("a* {return 1} default {set z 9}"),
    ];
    let words = tcl_registry::InvocationWords::structured(Literal("switch"), &arguments)
        .with_dialect(dialect);
    let selected = registry
        .resolve_structured_invocation(words, dialect.authoring_query())
        .resolved()
        .unwrap();
    assert!(case_layout_on_normal_source_continuation(&selected, values).is_none());
    let logical = case_layout_on_logical_source_continuation(&selected, values).unwrap();
    assert_eq!(logical.possible_bodies().bodies.len(), 2);
    assert!(logical.possible_bodies().selection_unknown);
    assert!(!selected.facts().arg_roles_complete);
    for arguments in [
        vec![Dynamic, Dynamic, Literal("a* {break}")],
        vec![Literal("-glob"), Dynamic, Dynamic],
        vec![Literal("-glob"), Dynamic, Literal("a*"), Literal("break")],
    ] {
        let words = tcl_registry::InvocationWords::structured(Literal("switch"), &arguments)
            .with_dialect(dialect);
        if let Some(selected) = registry
            .resolve_structured_invocation(words, dialect.authoring_query())
            .resolved()
        {
            assert!(case_layout_on_logical_source_continuation(&selected, values).is_none());
        }
    }
    for version in tcl_dialect::TclVersion::ALL {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        let words = tcl_registry::InvocationWords::structured(Literal("switch"), &arguments)
            .with_dialect(dialect);
        if let Some(selected) = registry
            .resolve_structured_invocation(words, dialect.authoring_query())
            .resolved()
        {
            assert!(case_layout_on_logical_source_continuation(&selected, values).is_none());
        }
    }
}

#[test]
fn normal_case_source_layout_refuses_other_versions_and_unrepresented_shapes() {
    super::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    for (version, arguments) in [
        (
            tcl_dialect::TclVersion::V8_4,
            vec![Literal("-glob"), Dynamic, Literal("a* {break}")],
        ),
        (
            tcl_dialect::TclVersion::V8_6,
            vec![Dynamic, Literal("a"), Literal("a* {break}")],
        ),
        (
            tcl_dialect::TclVersion::V8_6,
            vec![Literal("-glob"), Dynamic, Dynamic],
        ),
        (
            tcl_dialect::TclVersion::V8_6,
            vec![Literal("-glob"), Dynamic, Literal("a* {break} dangling")],
        ),
        (
            tcl_dialect::TclVersion::V8_6,
            vec![
                Literal("-regexp"),
                Literal("-matchvar"),
                Literal("v"),
                Dynamic,
                Literal("a* {break}"),
            ],
        ),
        (
            tcl_dialect::TclVersion::V8_6,
            vec![Literal("-glob"), Expanded, Literal("a* {break}")],
        ),
        (
            tcl_dialect::TclVersion::V8_6,
            vec![Literal("-glob"), Dynamic, Literal("a*"), Literal("break")],
        ),
    ] {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        let selected = registry
            .resolve_structured_invocation(
                tcl_registry::InvocationWords::structured(Literal("switch"), &arguments)
                    .with_dialect(dialect),
                dialect.authoring_query(),
            )
            .resolved()
            .unwrap();
        let config = tcl_lexer::LexerConfig::default();
        assert!(
            case_layout_on_normal_source_continuation(
                &selected,
                tcl_syntax::word_rules::WordValueRules::from_config(&config),
            )
            .is_none(),
        );
    }
}
