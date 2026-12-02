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

use tcl_registry::mathfunc::*;

#[test]
fn selected_fixed_math_metadata_survives_command_surface_projection() {
    super::install_surfaces();
    // Implementation contract: naming.expression.original-function-navigation
    // docs/design/analysis/name-resolution-proofs/original-function-navigation.md
    for name in ["tcl8.4", "jim"] {
        let profile = tcl_registry::model::ingress::resolve_environment(name).analyser_profile();
        let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
        let native = if name == "jim" {
            tcl_native_model::InvocationDialect::of_point(
                tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
            )
        } else {
            assert!(registry.get("::tcl::mathfunc::abs").is_none(), "{name}");
            tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_4)
        };
        assert_eq!(
            native_function_dispatch(native),
            Some(NativeMathFunctionDispatch::FixedTable)
        );
        assert!(
            !registry
                .effective_semantics_for_dialect(native)
                .binding_names()
                .contains("::tcl::mathfunc::abs"),
            "source metadata cannot establish a Native wrapper command"
        );
        assert!(
            registry
                .selected_math_function_spec("abs", NativeMathFunctionDispatch::FixedTable,)
                .is_some(),
            "{name}"
        );
        if name == "jim" {
            // A missing inherited-source roster fails open by its own
            // contract; that metadata is independent of actual dispatch.
            let unmeasured = tcl_native_model::InvocationDialect::of_point(
                tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
            );
            assert_eq!(native_function_dispatch(unmeasured), None);
            assert!(
                registry
                    .effective_semantics_for_dialect(unmeasured)
                    .binding_names()
                    .is_empty()
            );
        } else {
            assert!(
                registry
                    .selected_math_function_spec(
                        "::tcl::mathfunc::abs",
                        NativeMathFunctionDispatch::CommandTable,
                    )
                    .is_none(),
                "{name}"
            );
        }
        assert!(
            registry
                .selected_math_function_spec(
                    "unknown_fixed_function",
                    NativeMathFunctionDispatch::FixedTable,
                )
                .is_none(),
            "{name}"
        );
    }
}
#[test]
fn double_scalar_protocol_requires_selected_c_implementation_and_exact_operand() {
    super::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    for version in tcl_dialect::TclVersion::ALL {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        let values = [tcl_registry::InvocationWord::DynamicNonOption];
        if version == tcl_dialect::TclVersion::V8_4 {
            let protocol = registry
                .fixed_scalar_math_protocol(dialect, "::tcl::mathfunc::double", Some(1), 1)
                .unwrap();
            assert_eq!(protocol.operand_at(), 0);
            assert_eq!(
                protocol.result_production(),
                tcl_registry::native_result::NativeNumericResultProduction::Double
            );
        } else {
            let words = tcl_registry::InvocationWords::structured(
                tcl_registry::InvocationWord::Literal("::tcl::mathfunc::double"),
                &values,
            )
            .with_dialect(dialect);
            let mut facts = registry
                .resolve_structured_invocation(words, dialect.authoring_query())
                .resolved()
                .unwrap()
                .facts();
            let protocol = facts
                .normal_scalar_math_protocol(words.arguments())
                .unwrap();
            assert_eq!(protocol.operand_at(), 0);
            assert_eq!(
                protocol.numeric_operand_policy(),
                NativeMathNumericOperandPolicy::PreserveCategory
            );
            facts.refine_scalar_math_input_effects(words.arguments(), false);
            assert!(facts.effects.requires_world_barrier());
            assert!(!facts.is_pure());
            facts.successful_handler = None;
            assert!(
                facts
                    .normal_scalar_math_protocol(words.arguments())
                    .is_none()
            );
        }
    }
    let jim = tcl_native_model::InvocationDialect::of_point(
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
    );
    assert!(
        registry
            .fixed_scalar_math_protocol(jim, "::tcl::mathfunc::double", Some(1), 1)
            .is_none()
    );
}
#[test]
fn fixed_scalar_math_requires_native_registration_identity_and_arity() {
    super::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    for dialect in [
        tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_4),
        tcl_native_model::InvocationDialect::of_point(tcl_dialect::model::DialectPoint::canonical(
            tcl_dialect::model::Release::JIM_0_84,
        )),
    ] {
        let protocol = registry
            .fixed_scalar_math_protocol(dialect, "::tcl::mathfunc::sqrt", Some(1), 1)
            .unwrap();
        assert_eq!(
            protocol.result_production(),
            tcl_registry::native_result::NativeNumericResultProduction::Double
        );
        assert_eq!(
            protocol.numeric_operand_policy(),
            if dialect.family() == Some(tcl_dialect::model::Family::Jim) {
                NativeMathNumericOperandPolicy::WeakenToNumeric
            } else {
                NativeMathNumericOperandPolicy::PreserveCategory
            }
        );
        assert!(
            registry
                .fixed_scalar_math_protocol(dialect, "sqrt", Some(1), 1)
                .is_none()
        );
        assert!(
            registry
                .fixed_scalar_math_protocol(dialect, "::tcl::mathfunc::sqrt", None, 1)
                .is_none()
        );
        assert!(
            registry
                .fixed_scalar_math_protocol(dialect, "::tcl::mathfunc::sqrt", Some(1), 2)
                .is_none()
        );
        assert!(
            registry
                .fixed_scalar_math_protocol(dialect, "::tcl::mathfunc::abs", Some(1), 1)
                .is_none()
        );
    }
    assert!(
        registry
            .fixed_scalar_math_protocol(
                tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V9_1),
                "::tcl::mathfunc::sqrt",
                Some(1),
                1
            )
            .is_none()
    );
}

fn profile(name: &str) -> &'static tcl_dialect::DialectProfile {
    tcl_registry::model::ingress::resolve_environment(name).analyser_profile()
}
#[test]
fn math_function_spec_serves_registry_hover_data_under_the_expr_gate() {
    super::install_surfaces();
    let reg = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let spec = reg
        .math_function_spec("sin", profile("tcl8.6"))
        .expect("sin has registry data under 8.6");
    assert_eq!(spec.name, "::tcl::mathfunc::sin");
    assert!(spec.hover.is_some(), "hover data must come from the spec");
    // The 8.4 profile still gets `sin`'s spec for the in-expr spelling,
    // even though the spec's own command-table gate is TCL85_PLUS.
    assert!(reg.math_function_spec("sin", profile("tcl8.4")).is_some());
    // Version gate: `isnan` is 9.0+.
    let reg9 = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    assert!(
        reg9.math_function_spec("isnan", profile("tcl9.0"))
            .is_some()
    );
    assert!(reg.math_function_spec("isnan", profile("tcl8.6")).is_none());
    // TN: not a math function.
    assert!(reg.math_function_spec("puts", profile("tcl8.6")).is_none());
}
#[test]
fn math_function_names_are_bare_sorted_and_gated() {
    super::install_surfaces();
    let reg = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let names = reg.math_function_names(profile("tcl9.0"));
    assert!(names.contains(&"sin"), "{names:?}");
    assert!(names.contains(&"max"), "{names:?}");
    assert!(names.contains(&"isnan"), "{names:?}");
    assert!(!names.contains(&"gamma"), "9.1-only: {names:?}");
    assert!(
        names.windows(2).all(|w| w[0] < w[1]),
        "sorted + deduped: {names:?}"
    );
    assert!(
        names.iter().all(|n| !n.contains("::")),
        "bare names only: {names:?}"
    );
    let names84 = reg.math_function_names(profile("tcl8.4"));
    assert!(names84.contains(&"sin"));
    assert!(!names84.contains(&"max"), "8.5-only: {names84:?}");
}
