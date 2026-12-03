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

//! Moved from `tcl-compiler/src/command_binding/math_occurrence.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_compiler::command_binding::*;

fn authored_calls(source: &str, profile: &str) -> Vec<SourceMathInvocation> {
    let selected = tcl_dialect::DialectProfile::find(profile).unwrap();
    let registry = tcl_registry::model::ingress::static_context_for_profile(selected).commands();
    let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::for_profile(Some(selected)),
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(selected)),
            ..Default::default()
        },
    );
    let original = tcl_names::origin::ExecutedScriptSource::contiguous(
        Arc::clone(bindings.source_origin().unwrap()),
        source,
        0,
    )
    .unwrap();
    bindings.math_invocations_for_script(registry.facts(), &original)
}

#[test]
fn conditional_math_occurrence_keeps_original_topology_without_native_authority() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let calls = authored_calls("expr {abs(-3)}", profile);
        assert_eq!(calls.len(), 1, "{profile}");
        let call = &calls[0];
        let conditional = call
            .conditional()
            .expect("missing actual entry retains a conditional obligation");
        assert!(call.reached().is_none());
        assert_eq!(call.site, 6);
        assert_eq!(call.function, "abs");
        assert_eq!(conditional.arity(), 1);
        assert_eq!(conditional.source().try_text().unwrap(), "abs(-3)");
        assert!(tcl_compiler::math_function_binding::native_fold_dependency(call).is_none());
        let bindings = tcl_compiler::math_function_binding::ExpressionMathBindings::for_origin(
            &calls,
            Some(conditional.source()),
            Some(call.site),
        );
        assert!(!bindings.proves_intrinsic("abs", 0));
        assert!(
            bindings
                .resolved_call_for_value_analysis("abs", 0)
                .is_none()
        );
        let mut relocated = call.clone();
        relocated.site += 1;
        assert!(relocated.conditional().is_none());
        assert!(relocated.reached().is_none());
        let mut changed = call.clone();
        changed.function = "sqrt".to_owned();
        assert!(changed.conditional().is_none());
    }
}

#[test]
fn replaced_or_unknown_expression_handler_cannot_supply_function_topology() {
    crate::install_surfaces();
    // #2427: a bare undefined command no longer widens the command table; an autoload index entry in view keeps this device unbounded.
    for prefix in [
        "rename expr original; proc expr args {return custom}; ",
        "set auto_index(unknownfuture) {source lib.tcl}; unknownfuture; ",
    ] {
        assert!(
            authored_calls(&format!("{prefix}expr {{abs(-3)}}"), "tcl9.0").is_empty(),
            "{prefix}"
        );
    }
}
#[test]
fn actual_function_observations_do_not_inherit_declared_preview_issuer() {
    crate::install_surfaces();
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(name).unwrap();
        let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
        let native: crate::unit_support::native_entry::CapturedNativeEntry =
            crate::unit_support::native_entry::captured_native_entry(profile);
        for entered in [false, true] {
            let source = if entered {
                "proc f {} {expr {abs(-3)}}; f"
            } else {
                "proc f {} {expr {abs(-3)}}"
            };
            let bindings =
                tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
                    source,
                    tcl_lexer::LexerConfig::for_profile(Some(profile)),
                    registry.facts(),
                    tcl_compiler::command_binding::SourceAnalysisOptions {
                        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
                            profile,
                        )),
                        native_entry: Some(&native),
                        ..Default::default()
                    },
                );
            let original = tcl_names::origin::ExecutedScriptSource::contiguous(
                Arc::clone(bindings.source_origin().unwrap()),
                source,
                0,
            )
            .unwrap();
            let calls = bindings.math_invocations_for_script(registry.facts(), &original);
            assert_eq!(calls.len(), 1, "{name}: entered={entered}");
            if entered {
                assert!(calls[0].reached().is_some(), "{name}");
                assert!(calls[0].conditional().is_none());
            } else {
                assert!(calls[0].reached().is_none(), "{name}");
                assert!(calls[0].conditional().is_some());
                assert!(
                    tcl_compiler::math_function_binding::native_fold_dependency(&calls[0])
                        .is_none()
                );
            }
        }
    }
}
