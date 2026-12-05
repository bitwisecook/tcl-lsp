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
use tcl_registry::NativeWordSelection;
use tcl_registry::native_compilation::{
    NativeCompilationContext, NativeCompilationFrame, NativeCompilationMode,
    NativeCompilationSelection,
};
use tcl_registry::native_compiler_words::NativeCompilerWords;
use tcl_registry::native_upvar_compilation::compile_native_upvar;
use tcl_syntax::native_string::NativeStringProtocol;
// tcl-lsp-no-smoke-include
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../tcl-registry/tests/data/native_upvar_info_exists/cases.rs"
));

fn capture_plan(source: &[u8], version: TclVersion) -> tcl_lexer::NativeScriptWordsPlan {
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
    native_script_words_in(
        SourceImage::native(source),
        Span::new(0, u32::try_from(source.len()).unwrap()),
        LexerConfig::from_grammar(dialect.lexer_grammar),
    )
    .unwrap()
}

fn context() -> NativeCompilationContext {
    NativeCompilationContext {
        mode: NativeCompilationMode::BytecodeObject,
        frame: NativeCompilationFrame::ProcedureCode,
        loop_depth: 0,
        catch_depth: Some(0),
    }
}

#[test]
fn original_upvar_selection_matches_native_compiler_opcode_presence() {
    crate::install_surfaces();
    let tables = [
        (
            TclVersion::V8_4,
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../tcl-registry/tests/data/native_upvar_info_exists/8.4.20.txt"
            )),
        ),
        (
            TclVersion::V8_5,
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../tcl-registry/tests/data/native_upvar_info_exists/8.5.19.txt"
            )),
        ),
        (
            TclVersion::V8_6,
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../tcl-registry/tests/data/native_upvar_info_exists/8.6.18.txt"
            )),
        ),
        (
            TclVersion::V9_0,
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../tcl-registry/tests/data/native_upvar_info_exists/9.0.4.txt"
            )),
        ),
        (
            TclVersion::V9_1,
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../tcl-registry/tests/data/native_upvar_info_exists/9.1.0.txt"
            )),
        ),
    ];
    let registry = tcl_registry::CommandRegistry::build_default();
    let mut checked = 0;
    for (version, table) in tables {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        let spec = registry
            .native_compilation_for_registration("upvar", dialect)
            .unwrap();
        assert_eq!(
            spec.compiler_hook_presence(dialect),
            Some(version >= TclVersion::V8_5)
        );
        for row in table.lines().filter(|row| row.starts_with("R|")) {
            let fields: Vec<_> = row.split('|').collect();
            let case = fields[1].parse::<usize>().unwrap();
            if !CASES[case].starts_with("upvar ") {
                continue;
            }
            let plan = capture_plan(CASES[case].as_bytes(), version);
            if let Some(tail) = plan.fatal_tail {
                assert_eq!(version, TclVersion::V8_4);
                assert_eq!(case, 10);
                assert_eq!(plan.commands.len(), 0);
                assert_eq!(tail.command_start, 0);
                assert_eq!(tail.cut.command, 0);
                assert_eq!(tail.cut.message, "extra characters after close-brace");
                assert_eq!(fields[2], "1");
                assert_eq!(
                    fields[6],
                    "6578747261206368617261637465727320616674657220636c6f73652d6272616365"
                );
                assert_eq!(fields[7].len(), 0);
                checked += 1;
                continue;
            }
            let original = plan.commands.into_iter().next().unwrap().words;
            let words =
                NativeCompilerWords::capture(&original, NativeStringProtocol::C(version)).unwrap();
            let selected = spec.select_native_words(&words, 1, Some(dialect), context());
            if version == TclVersion::V8_4 {
                assert_eq!(selected, NativeCompilationSelection::Generic);
            }
            assert_eq!(
                matches!(selected, NativeCompilationSelection::Inline { .. }),
                fields[7].contains("upvar:"),
                "{version:?}/{case}"
            );
            if matches!(selected, NativeCompilationSelection::Inline { .. }) {
                let recipe = compile_native_upvar(&words, 1, version, context()).unwrap();
                assert_eq!(
                    recipe.bindings.len(),
                    fields[7].matches("upvar:").count(),
                    "{version:?}/{case}"
                );
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 80);
}
