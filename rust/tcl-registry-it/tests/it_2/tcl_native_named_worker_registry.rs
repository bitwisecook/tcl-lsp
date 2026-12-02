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
use tcl_native_model::InvocationDialect;
use tcl_registry::native_compiler_words::NativeCompilerWords;
use tcl_registry::native_instruction_plan::{
    NativeNamedInvocationWord, NativeNamedWorkerCompilation, native_named_worker_instruction,
};
use tcl_syntax::native_string::NativeStringProtocol;

#[test]
fn installed_named_worker_uses_original_post_selector_operands() {
    crate::install_surfaces();
    use tcl_registry::native_compiler_word_projection::NativeCompilerWordOperand as Operand;
    let registry = tcl_registry::CommandRegistry::build_default();
    for version in [
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        let dialect = InvocationDialect::for_version(version);
        let spec = registry
            .native_compilation_for_registration("::tcl::info::locals", dialect)
            .unwrap();
        let profile = tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
        for (source, operand_count, accepted) in [
            (b"info locals".as_slice(), 0, true),
            (b"info loc $pattern".as_slice(), 1, true),
            (b"info locals {*}{a*}".as_slice(), 1, true),
            (b"info locals a b".as_slice(), 2, false),
            (b"info locals {*}$patterns".as_slice(), 1, false),
        ] {
            let image = SourceImage::native(source);
            let script = native_script_words_in(
                image.clone(),
                Span::new(0, u32::try_from(image.len()).unwrap()),
                LexerConfig::from_grammar(profile.grammar),
            )
            .unwrap();
            let words = NativeCompilerWords::capture(
                &script.commands[0].words,
                NativeStringProtocol::C(version),
            )
            .unwrap();
            let result =
                native_named_worker_instruction(spec, &words, 2, dialect, b"::actual:::locals");
            if !accepted || version == TclVersion::V8_5 {
                assert_eq!(result, NativeNamedWorkerCompilation::Generic);
                continue;
            }
            let NativeNamedWorkerCompilation::Named(recipe) = result else {
                panic!("selected installed worker recipe: {source:?}")
            };
            assert_eq!(recipe.name, b"::actual:::locals");
            assert_eq!(recipe.arguments_from, 1);
            assert_eq!(recipe.words.len(), operand_count);
            assert!(recipe.expanded.iter().all(|expanded| !expanded));
            if source == b"info loc $pattern" {
                assert_eq!(
                    recipe.words,
                    [NativeNamedInvocationWord::Original(Operand::Original(2))]
                );
            }
            assert_eq!(
                native_named_worker_instruction(
                    spec,
                    &words,
                    words.shapes().len() + 1,
                    dialect,
                    b"ignored"
                ),
                NativeNamedWorkerCompilation::Unavailable
            );
        }
    }
}
