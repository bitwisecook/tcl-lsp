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
use tcl_registry::NativeWordSelection;
use tcl_registry::native_compilation::{
    NativeCompilationContext, NativeCompilationFrame, NativeCompilationMode,
};
use tcl_registry::native_compiler_word_projection::NativeCompilerWordOperand;
use tcl_registry::native_compiler_words::NativeCompilerWords;
use tcl_registry::native_list_index_compilation::{
    NativeListIndexOperation, NativeListIndexUnavailable, compile_native_list_index,
};

// tcl-lsp-no-smoke-include
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../tcl-registry/tests/data/native_list_index_compilation/cases.rs"
));
pub const TABLES: &[(TclVersion, &str)] = &[
    (
        TclVersion::V8_4,
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../tcl-registry/tests/data/native_list_index_compilation/8.4.20.txt"
        )),
    ),
    (
        TclVersion::V8_5,
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../tcl-registry/tests/data/native_list_index_compilation/8.5.19.txt"
        )),
    ),
    (
        TclVersion::V8_6,
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../tcl-registry/tests/data/native_list_index_compilation/8.6.18.txt"
        )),
    ),
    (
        TclVersion::V9_0,
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../tcl-registry/tests/data/native_list_index_compilation/9.0.4.txt"
        )),
    ),
    (
        TclVersion::V9_1,
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../tcl-registry/tests/data/native_list_index_compilation/9.1.0.txt"
        )),
    ),
];
#[test]
fn original_list_index_recipes_match_95_native_instruction_and_result_windows() {
    crate::install_surfaces();
    // Native proof naming.list-index.literal-native-instruction-coordinates:
    // docs/design/analysis/name-resolution-proofs/list-index-literal-native-instruction-coordinates.md
    // Native proof naming.list-index.multi-path-and-empty-validation:
    // docs/design/analysis/name-resolution-proofs/list-index-multi-path-and-empty-validation.md
    // Native proof naming.list-index.expansion-and-abrupt-child-boundaries:
    // docs/design/analysis/name-resolution-proofs/list-index-expansion-and-abrupt-child-boundaries.md
    let registry = tcl_registry::CommandRegistry::build_default();
    let mut windows = 0;
    for &(version, table) in TABLES {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        let spec = registry
            .native_compilation_for_registration("lindex", dialect)
            .unwrap();
        for row in table.lines() {
            let fields: Vec<_> = row.split('|').collect();
            let source = CASES[fields[0].parse::<usize>().unwrap()];
            if fields[7].is_empty() {
                windows += 1;
                continue;
            }
            let parsed = tcl_lexer::native_script_words_in(
                tcl_lexer::SourceImage::native(source.as_bytes()),
                tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
                tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
            )
            .unwrap();
            let words = NativeCompilerWords::capture(
                &parsed.commands[0].words,
                tcl_syntax::native_string::NativeStringProtocol::C(version),
            )
            .unwrap();
            let context = NativeCompilationContext {
                mode: NativeCompilationMode::BytecodeObject,
                frame: NativeCompilationFrame::ProcedureCode,
                ..Default::default()
            };
            let selection = spec.select_native_words(&words, 1, Some(dialect), context);
            if !fields[7].is_empty() {
                assert!(
                    matches!(
                        selection,
                        tcl_registry::native_compilation::NativeCompilationSelection::Inline { .. }
                    ),
                    "{version:?}/{source}"
                );
                let recipe = compile_native_list_index(&words, 1, version).unwrap();
                let operation = match recipe.operation {
                    NativeListIndexOperation::Single => {
                        if version == TclVersion::V8_4 {
                            "listindex".to_owned()
                        } else {
                            "listIndex".to_owned()
                        }
                    }
                    NativeListIndexOperation::Multi(count) => format!("lindexMulti:{count}"),
                    NativeListIndexOperation::Immediate(index) => {
                        format!("listIndexImm:{}", index.encoded())
                    }
                };
                assert_eq!(operation, fields[7], "{version:?}/{source}");
            }
            windows += 1;
        }
    }
    assert_eq!(windows, 95);
}

#[test]
fn original_list_index_expansion_preserves_decline_and_projected_operands() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    for version in [
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        let spec = registry
            .native_compilation_for_registration("lindex", dialect)
            .unwrap();
        let context = NativeCompilationContext {
            mode: NativeCompilationMode::BytecodeObject,
            frame: NativeCompilationFrame::ProcedureCode,
            ..Default::default()
        };
        for (source, compiled) in [("lindex $x {*}$i", false), ("lindex {*}{a b} 0", true)] {
            let parsed = tcl_lexer::native_script_words_in(
                tcl_lexer::SourceImage::native(source.as_bytes()),
                tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
                tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
            )
            .unwrap();
            let words = NativeCompilerWords::capture(
                &parsed.commands[0].words,
                tcl_syntax::native_string::NativeStringProtocol::C(version),
            )
            .unwrap();
            let selected = spec.select_native_words(&words, 1, Some(dialect), context);
            if compiled {
                assert!(matches!(
                    selected,
                    tcl_registry::native_compilation::NativeCompilationSelection::Inline { .. }
                ));
                let recipe = compile_native_list_index(&words, 1, version).unwrap();
                assert_eq!(recipe.operation, NativeListIndexOperation::Multi(3));
                assert!(matches!(
                    recipe.operands[0],
                    NativeCompilerWordOperand::LiteralExpansion {
                        original_word: 1,
                        ..
                    }
                ));
            } else {
                assert_eq!(
                    selected,
                    tcl_registry::native_compilation::NativeCompilationSelection::Generic
                );
                assert_eq!(
                    compile_native_list_index(&words, 1, version),
                    Err(NativeListIndexUnavailable::Expansion)
                );
            }
            assert_eq!(
                spec.select_native_words(&words, 1, None, context),
                tcl_registry::native_compilation::NativeCompilationSelection::Unknown
            );
        }
    }
}
