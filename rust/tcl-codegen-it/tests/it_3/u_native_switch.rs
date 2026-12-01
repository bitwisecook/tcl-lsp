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

#[allow(unused_imports)]
use tcl_codegen::codegen::{CodegenCtx, Op, Operand};
#[allow(unused_imports)]
use tcl_lexer::{LexerConfig, SourceImage, Span};
#[allow(unused_imports)]
use tcl_registry::CommandRegistry;
fn bytes(hex: &str) -> Vec<u8> {
    hex.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}
#[test]
fn unentered_switch_arms_keep_original_cpp_namespace_and_return_operands() {
    crate::install_surfaces();
    use tcl_runtime_api::CompileService;
    for name in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(name).unwrap();
        let entry: crate::test_support::CapturedNativeEntry =
            crate::test_support::captured_native_entry(profile);
        let service = tcl_codegen::compile_service::BytecodeCompileService::for_profile(profile);
        let source = tcl_lexer::SourceImage::native(
            b"switch $x {A {return ONE} default {return OTHER}}".as_slice(),
        );
        let parameters = [tcl_core_types::NameBytes::from("x")];
        let namespace = tcl_core_types::ByteNamespacePath::root();
        let module = service
            .compile_procedure_bytes_with_entry(
                tcl_runtime_api::ProcedureCompileTargetBytes {
                    source: &source,
                    parameters: &parameters,
                    namespace: &namespace,
                },
                profile,
                &entry,
                tcl_runtime_api::ProcedureDispatch::Optimised,
            )
            .expect("original compiler visits both arms without entering either");
        for value in [b"ONE".as_slice(), b"OTHER".as_slice()] {
            assert!(
                module
                    .top_level
                    .literals
                    .entries()
                    .iter()
                    .any(|literal| literal.bytes() == value),
                "{name}: {value:?}"
            );
        }
        assert!(
            !module
                .top_level
                .instructions
                .iter()
                .any(|instruction| instruction.comment.starts_with("barrier:")),
            "{name}"
        );
        assert_eq!(module.source, source);
        module
            .top_level
            .validate_native_compilation_entry()
            .unwrap();
    }
}

#[test]
fn compile_service_keeps_masked_switch_arms_out_of_executable_visits() {
    crate::install_surfaces();
    use tcl_runtime_api::CompileService;
    for name in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(name).unwrap();
        let entry: crate::test_support::CapturedNativeEntry =
            crate::test_support::captured_native_entry(profile);
        let service = tcl_codegen::compile_service::BytecodeCompileService::for_profile(profile);
        let source = tcl_lexer::SourceImage::native(
            b"switch $x {A {return ONE} A {error MASKED} default {return OTHER}}".as_slice(),
        );
        let parameters = [tcl_core_types::NameBytes::from("x")];
        let namespace = tcl_core_types::ByteNamespacePath::root();
        let module = service
            .compile_procedure_bytes_with_entry(
                tcl_runtime_api::ProcedureCompileTargetBytes {
                    source: &source,
                    parameters: &parameters,
                    namespace: &namespace,
                },
                profile,
                &entry,
                tcl_runtime_api::ProcedureDispatch::Optimised,
            )
            .expect("native duplicate arm masking retains original compiler visits");
        assert!(
            module
                .top_level
                .literals
                .entries()
                .iter()
                .any(|value| value.bytes() == b"ONE")
        );
        assert!(
            module
                .top_level
                .literals
                .entries()
                .iter()
                .any(|value| value.bytes() == b"OTHER")
        );
        assert!(
            !module
                .top_level
                .literals
                .entries()
                .iter()
                .any(|value| value.bytes() == b"MASKED")
        );
        module
            .top_level
            .validate_native_compilation_entry()
            .unwrap();
    }
}

#[test]
fn native_switch_emission_matches_56_original_compiler_frontiers() {
    crate::install_surfaces();
    let mut compared = 0;
    for row in include_str!("../../../tcl-registry/tests/data/registered-switch56.tsv").lines() {
        let fields = tcl_test_support::fixture::tsv_fields(row).collect::<Vec<_>>();
        let release = match fields[0] {
            "8.5.19" => "tcl8.5",
            "8.6.18" => "tcl8.6",
            "9.0.4" => "tcl9.0",
            "9.1.0" => "tcl9.1",
            _ => panic!("native version"),
        };
        let context =
            crate::compiled::entry_procedure(release, &["x"], &bytes(fields[2])).top_level_body;
        let selected = context
            .instructions
            .iter()
            .any(|instruction| instruction.native_switch_version.is_some());
        assert_eq!(
            selected,
            fields[5] == "inline",
            "{}/{}",
            fields[0],
            fields[1]
        );
        if selected {
            assert!(
                !context
                    .instructions
                    .iter()
                    .any(|instruction| matches!(instruction.op, Op::INVOKE_STK1 | Op::INVOKE_STK4)),
                "inline Switch retains original body instructions: {}/{}",
                fields[0],
                fields[1]
            );
            assert!(
                !context
                    .literals
                    .entries()
                    .iter()
                    .any(|literal| literal.bytes().is_empty()),
                "terminal default emits no implicit empty literal: {}/{}",
                fields[0],
                fields[1]
            );
            if fields[1] == "8" {
                assert!(
                    !context
                        .literals
                        .entries()
                        .iter()
                        .any(|literal| literal.bytes() == b"MASKED")
                );
            }
        }
        compared += 1;
    }
    assert_eq!(compared, 56);
}
