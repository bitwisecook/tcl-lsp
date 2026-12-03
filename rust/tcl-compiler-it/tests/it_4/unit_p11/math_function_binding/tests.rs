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

//! Moved from `tcl-compiler/src/math_function_binding.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_compiler::math_function_binding::*;
use tcl_names::origin::ExecutedScriptSource;
use tcl_names::origin::SourceOriginId;

#[test]
fn materialised_preparation_requires_the_exact_invocation_and_source() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.1").commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_profile(
        r#"set a 3; set b 4; set r [expr "$a + $b"]"#,
        registry.facts(),
        false,
        registry.profile().unwrap(),
    );
    let mut script = unit.ir_module.top_level.clone();
    let proof = script
        .facts
        .expression_preparations
        .first()
        .unwrap()
        .clone();
    let query = ExpressionMathBindings::new(&script, None);
    let prepared = query.at_invocation(proof.invocation.offset).unwrap();
    assert_eq!(prepared.preparation(), Some(&proof));
    assert_eq!(proof.witness.source(), "3 + 4");
    assert!(query.at_invocation(proof.invocation.offset + 1).is_none());
    let mut conflicting = proof.clone();
    let origin = Arc::new(SourceOriginId::authored(&Arc::from("3 + 4")));
    conflicting.source = Arc::new(ExecutedScriptSource::contiguous(origin, "3 + 4", 0).unwrap());
    script.facts.expression_preparations.push(conflicting);
    assert!(
        ExpressionMathBindings::new(&script, None)
            .at_invocation(proof.invocation.offset)
            .is_none()
    );
    script.executed_source = None;
    assert!(
        ExpressionMathBindings::new(&script, None)
            .at_invocation(proof.invocation.offset)
            .is_none()
    );
}

#[test]
fn executable_math_requires_actual_closed_operand_effects() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let selected_profile = tcl_dialect::DialectProfile::find(profile).unwrap();
        let entry: crate::unit_support::native_entry::CapturedNativeEntry =
            crate::unit_support::native_entry::captured_native_entry(selected_profile);
        let registry = tcl_registry::model::ingress::static_context_for(profile).commands();
        for (source, closed, hosted) in [
            ("expr {sqrt(49)}", profile != "tcl8.4", profile == "tcl8.4"),
            ("expr {sqrt(49)}", false, true),
            ("proc f {} {incr x; expr {sqrt($x)}}; f", true, true),
            ("proc f {input} {expr {sqrt($input)}}", false, true),
        ] {
            let inventory =
                tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
                    source,
                    tcl_lexer::LexerConfig::for_profile(registry.profile()),
                    registry.facts(),
                    tcl_compiler::command_binding::SourceAnalysisOptions {
                        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
                            selected_profile,
                        )),
                        native_entry: hosted.then_some(&entry),
                        native_compilation:
                            tcl_compiler::environment_ingress::authoring_native_compilation(),
                        ..Default::default()
                    },
                );
            let script = ExecutedScriptSource::contiguous(
                Arc::clone(inventory.source_origin().unwrap()),
                source,
                0,
            )
            .unwrap();
            let calls = inventory.implicit_math_invocations_for_script(&script);
            let site = u32::try_from(source.find("sqrt").unwrap()).unwrap();
            let bindings = ExpressionMathBindings::for_origin(&calls, Some(&script), Some(site));
            assert!(
                bindings
                    .resolved_call_for_value_analysis("sqrt", 0)
                    .is_some(),
                "actual implementation must remain known: {profile}: {source}"
            );
            assert_eq!(
                bindings.resolved_call("sqrt", 0).is_some(),
                closed,
                "{profile}: {source}; hosted={hosted}"
            );
            if closed {
                let call = bindings.resolved_call("sqrt", 0).unwrap();
                assert!(native_fold_dependency(call.invocation).is_some());
                assert!(bindings.proves_intrinsic_for_erasure("sqrt", 0));
            } else {
                assert!(!bindings.proves_intrinsic_for_erasure("sqrt", 0));
            }
        }
    }
}
