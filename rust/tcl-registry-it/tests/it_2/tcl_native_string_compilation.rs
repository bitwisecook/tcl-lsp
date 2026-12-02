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

use tcl_dialect::TclVersion;
use tcl_lexer::{LexerConfig, SourceImage, Span, native_script_words_in};
use tcl_registry::native_compiler_words::NativeCompilerWords;
use tcl_registry::native_string_compilation::NativeStringMatchScope;
use tcl_syntax::native_string::NativeStringProtocol;

#[test]
fn monolithic_member_refinement_uses_the_exact_rooted_registration_descriptor() {
    use tcl_registry::native_compilation::NativeCompilationGrammar;
    crate::install_surfaces();
    let mut registry = tcl_registry::CommandRegistry::build_default();
    let dialect = tcl_native_model::InvocationDialect::for_version(TclVersion::V8_4);
    let shipped = registry
        .get_for_surface("string", dialect.authoring_query())
        .unwrap();
    let rooted = Box::leak(Box::new(tcl_registry::CommandSpec {
        name: "::selected_string_registration",
        ..shipped.clone()
    }));
    registry.insert_static(rooted);
    let source = b"renamed match * $subject";
    let parsed = native_script_words_in(
        SourceImage::native(source.as_slice()),
        Span::new(0, u32::try_from(source.len()).unwrap()),
        LexerConfig::from_grammar(tcl_dialect::DialectProfile::find("tcl8.4").unwrap().grammar),
    )
    .unwrap();
    let words = NativeCompilerWords::capture(
        &parsed.commands[0].words,
        NativeStringProtocol::C(TclVersion::V8_4),
    )
    .unwrap();
    for identity in [
        "selected_string_registration",
        "::selected_string_registration",
    ] {
        let selected = registry
            .native_compilation_for_original_registration(identity, &words, 1, dialect)
            .unwrap();
        assert_eq!(
            selected.grammar,
            NativeCompilationGrammar::StringMatch(NativeStringMatchScope::PublicMember)
        );
    }
    assert!(
        registry
            .native_compilation_for_original_registration(
                "::::selected_string_registration",
                &words,
                1,
                dialect
            )
            .is_none()
    );
}

#[test]
fn monolithic_match_member_projection_preserves_registration_and_original_token_scope() {
    use tcl_registry::native_compilation::NativeCompilationGrammar;
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    for profile_name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(profile_name).unwrap();
        let dialect = tcl_native_model::InvocationDialect::of_profile(profile);
        for (source, plain_member) in [
            (b"string match * $subject".as_slice(), true),
            (b"renamed mat * $subject".as_slice(), true),
            (b"string {match} * $subject".as_slice(), false),
            (b"string \"match\" * $subject".as_slice(), false),
            (b"string $member * $subject".as_slice(), false),
            (b"string range A 0 1".as_slice(), false),
        ] {
            let parsed = native_script_words_in(
                SourceImage::native(source),
                Span::new(0, u32::try_from(source.len()).unwrap()),
                LexerConfig::from_grammar(profile.grammar),
            )
            .unwrap();
            let words = NativeCompilerWords::capture(
                &parsed.commands[0].words,
                NativeStringProtocol::C(dialect.tcl_version.unwrap()),
            )
            .unwrap();
            let selected = registry
                .native_compilation_for_original_registration("string", &words, 1, dialect)
                .unwrap();
            let c84 = profile_name == "tcl8.4";
            let refined = c84 && plain_member;
            assert_eq!(
                matches!(
                    selected.grammar,
                    NativeCompilationGrammar::StringMatch(NativeStringMatchScope::PublicMember)
                ),
                refined,
                "{profile_name}/{source:?}",
            );
            if !refined {
                // C84 compiles every other raw member token out of line.
                assert_eq!(
                    selected.grammar,
                    if c84 {
                        NativeCompilationGrammar::NoHook
                    } else {
                        NativeCompilationGrammar::Unresolved
                    },
                    "{profile_name}/{source:?}"
                );
            }
            assert!(
                registry
                    .native_compilation_for_original_registration(
                        "unissued_registration",
                        &words,
                        1,
                        dialect,
                    )
                    .is_none()
            );
        }
    }
}
