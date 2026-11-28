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

//! Readonly source targets retain their actual purpose and original owner.

use crate::analyser::ResolvedAnalysisInput;
use crate::command_binding::SourceAnalysisOptions;

fn input(logical: bool) -> ResolvedAnalysisInput {
    let environment = tcl_registry::model::ingress::resolve_known_environment("tcl8.6")
        .expect("known source fixture environment");
    let profile = if logical {
        tcl_dialect::DialectProfile::plain_tcl()
    } else {
        environment.analyser_profile()
    };
    ResolvedAnalysisInput::new(
        profile,
        profile,
        environment.default_context_registry(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    )
}

fn statement(
    source: &str,
    input: &ResolvedAnalysisInput,
    selected: &str,
    native: Option<&tcl_runtime_api::NativeCompilationEntry>,
) -> crate::ir::Statement {
    let mut lowerer = crate::lowering::Lowerer::with_config(
        input.borrowed_context_registry().commands(),
        input.lexer_config(),
    )
    .with_resolved_analysis_input(input.clone());
    if let Some(native) = native {
        lowerer.set_source_analysis_options(SourceAnalysisOptions {
            native_entry: Some(native),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
                input.analyser_profile(),
            )),
            native_compilation: crate::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        });
    }
    lowerer.lower(source);
    let module = lowerer.finish_module(source);
    assert_eq!(module.source_metadata_input.as_ref(), Some(input));
    let offset = u32::try_from(source.rfind(selected).unwrap()).unwrap();
    let mut statements = Vec::new();
    crate::ir::for_each_statement(&module.top_level, &mut |statement| {
        if statement.span().start() == offset {
            statements.push(statement.clone());
        }
    });
    assert_eq!(statements.len(), 1);
    statements.pop().unwrap()
}

#[test]
fn logical_callee_projection_retains_declaration_but_not_physical_allocation() {
    // naming.compiler.original-positioned-callee-body-availability
    // docs/design/analysis/name-resolution-proofs/original-positioned-callee-body-availability.md
    let input = input(true);
    let registry = input.borrowed_context_registry().commands();
    for (source, selected) in [
        ("proc available {} {}; available VALUE", "available VALUE"),
        (
            "proc available {} {}; interp alias {} ensure {} available; ensure VALUE",
            "ensure VALUE",
        ),
    ] {
        let statement = statement(source, &input, selected, None);
        let tokens = statement.tokens().unwrap();
        let binding = tokens.source_binding.as_ref().unwrap();
        let raw = binding.targets.clone();
        let targets = binding
            .original_logical_declaration_call_targets(tokens, &input, registry)
            .expect("closed original Logical procedure");
        assert_eq!(targets.len(), 1);
        assert!(raw[0].implementation_allocation.is_some());
        let mut expected = raw.clone();
        expected[0].implementation_allocation = None;
        assert_eq!(targets, expected);
        assert_eq!(binding.targets, raw);
        assert!(binding.proved_execution_target().is_none());
        assert!(binding.proved_handler_target().is_none());
        assert!(binding.native_compiler_admission.is_none());
        for axis in 0..3 {
            let mut changed = binding.clone();
            match axis {
                0 => changed.unknown = true,
                1 => changed.may_be_absent = true,
                2 => changed.targets.clear(),
                _ => unreachable!(),
            }
            assert!(
                changed
                    .original_logical_declaration_call_targets(tokens, &input, registry)
                    .is_none()
            );
        }
    }
}

#[test]
fn native_callee_advice_keeps_its_independently_retained_allocation() {
    // naming.compiler.original-positioned-callee-body-availability
    // docs/design/analysis/name-resolution-proofs/original-positioned-callee-body-availability.md
    let input = input(false);
    let captured = crate::environment_ingress::captured_native_entry(input.analyser_profile());
    let source = "proc available {} {}; available VALUE";
    let statement = statement(source, &input, "available VALUE", Some(captured.as_entry()));
    let tokens = statement.tokens().unwrap();
    let binding = tokens.source_binding.as_ref().unwrap();
    let advice = binding
        .original_declared_layout_advice(tokens, true)
        .expect("actual Native source declaration layout");
    assert_eq!(advice.targets(), binding.targets.as_slice());
    assert!(advice.targets()[0].implementation_allocation.is_some());
    assert!(
        binding
            .original_logical_declaration_call_targets(
                tokens,
                &input,
                input.borrowed_context_registry().commands(),
            )
            .is_none()
    );
}
