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

//! Installed list-append contract.

use tcl_dialect::{ListParse, TclVersion};
use tcl_native_model::InvocationDialect;
use tcl_registry::value_transfer::conditional_list_append::CONDITIONAL_LIST_APPEND_TRAITS;
use tcl_registry::value_transfer::{
    ConditionalSourceListAppend, LiteralInputs, OperandId, TargetId,
};
use tcl_registry::{
    CommandRegistry, InvocationArguments, InvocationWord, InvocationWords, TclType,
};

#[derive(Debug, Clone, Copy)]
enum SchemaChange {
    None,
}
fn selected_relation(
    environment: &str,
    arguments: &[&str],
    _: SchemaChange,
) -> Option<ConditionalSourceListAppend> {
    let profile =
        tcl_registry::model::ingress::resolve_known_environment(environment)?.unit_profile();
    let registry = CommandRegistry::build_default().project_for_profile(profile);
    let words: Vec<_> = arguments
        .iter()
        .copied()
        .map(InvocationWord::Literal)
        .collect();
    let arguments_view = InvocationArguments::structured(&words)
        .with_dialect(InvocationDialect::of_profile(profile));
    let selected = registry
        .resolve_structured_invocation(
            InvocationWords::from_arguments(InvocationWord::Literal("lappend"), arguments_view),
            Some(profile.surface_query()),
        )
        .resolved()?;
    let input = LiteralInputs::new(selected.canonical_command, None, arguments, Some(profile));
    selected.conditional_source_nonempty_list_append(&input)
}
#[test]
fn nonempty_c_list_append_describes_only_the_target_container() {
    super::install_surfaces();
    for version in TclVersion::ALL {
        for arguments in [&["out", "5"][..], &["out", "5", "2.5"][..]] {
            let relation = selected_relation(
                version.dialect_profile_name(),
                arguments,
                SchemaChange::None,
            )
            .expect("selected ordinary nonempty C handler");
            assert_eq!(relation.target(), TargetId(OperandId(0)));
            assert_eq!(relation.appended_operand_count(), arguments.len() - 1);
            let phase = relation.conditional_direct_phase();
            assert_eq!(phase.current_target(), relation.target());
            assert_eq!(phase.evaluated_value_operands(), 1..arguments.len());
            assert!(phase.conditionally_preserves_lookup());
            assert_eq!(relation.prior_representation_requirement(), TclType::List);
            assert_eq!(relation.stored_representation(), TclType::List);
            assert_eq!(relation.result_representation(), TclType::List);
            for invalid in [b"{".as_slice(), b"\"", b"{x}tail"] {
                assert!(relation.definitely_rejects_literal(invalid));
            }
            for conditional in [b"".as_slice(), b"5", b"5 2.5", b"\xff{", b"{\0", b"\"\0"] {
                assert!(!relation.definitely_rejects_literal(conditional));
            }
        }
    }
}

#[test]
fn list_append_refuses_no_value_and_unaudited_profiles() {
    super::install_surfaces();
    for version in TclVersion::ALL {
        assert!(
            selected_relation(version.dialect_profile_name(), &["out"], SchemaChange::None)
                .is_none()
        );
        assert!(
            selected_relation(version.dialect_profile_name(), &[], SchemaChange::None).is_none()
        );
    }
    for environment in ["jim", "tcl", "f5-irules", "tk"] {
        assert!(selected_relation(environment, &["out", "5"], SchemaChange::None).is_none());
    }
}

#[test]
fn list_append_refuses_unknown_expansion_and_mismatched_input_policy() {
    super::install_surfaces();
    let profile = tcl_registry::model::ingress::resolve_known_environment("tcl9.0")
        .unwrap()
        .unit_profile();
    let registry = CommandRegistry::build_default().project_for_profile(profile);
    for last in [InvocationWord::Expanded, InvocationWord::Opaque] {
        let words = [InvocationWord::Literal("out"), last];
        let selected = registry.resolve_structured_invocation(
            InvocationWords::from_arguments(
                InvocationWord::Literal("lappend"),
                InvocationArguments::structured(&words)
                    .with_dialect(InvocationDialect::of_profile(profile)),
            ),
            Some(profile.surface_query()),
        );
        if let Some(selected) = selected.resolved() {
            let input = LiteralInputs::new(
                selected.canonical_command,
                None,
                &["out", "5"],
                Some(profile),
            );
            assert!(
                selected
                    .conditional_source_nonempty_list_append(&input)
                    .is_none()
            );
        }
    }
    let words = [InvocationWord::Literal("out"), InvocationWord::Literal("5")];
    let selected = registry
        .resolve_structured_invocation(
            InvocationWords::from_arguments(
                InvocationWord::Literal("lappend"),
                InvocationArguments::structured(&words)
                    .with_dialect(InvocationDialect::of_profile(profile)),
            ),
            Some(profile.surface_query()),
        )
        .resolved()
        .unwrap();
    let mut changed_policy = InvocationDialect::of_profile(profile);
    changed_policy.word_values.list = ListParse::Lenient;
    let changed = registry
        .resolve_structured_invocation(
            InvocationWords::from_arguments(
                InvocationWord::Literal("lappend"),
                InvocationArguments::structured(&words).with_dialect(changed_policy),
            ),
            Some(profile.surface_query()),
        )
        .resolved()
        .unwrap();
    let input = LiteralInputs::new(
        changed.canonical_command,
        None,
        &["out", "5"],
        Some(profile),
    );
    assert!(
        changed
            .conditional_source_nonempty_list_append(&input)
            .is_none()
    );
    for other in [
        None,
        Some(
            tcl_registry::model::ingress::resolve_known_environment("tcl8.6")
                .unwrap()
                .unit_profile(),
        ),
    ] {
        let input = LiteralInputs::new(selected.canonical_command, None, &["out", "5"], other);
        assert!(
            selected
                .conditional_source_nonempty_list_append(&input)
                .is_none()
        );
    }
}

#[test]
fn list_append_shared_stock_traits_keep_the_original_generic_bits() {
    super::install_surfaces();
    let original = tcl_registry::Traits::FRAMELESS_RUNTIME
        | tcl_registry::Traits::NOT_PROC_FACTORY
        | tcl_registry::Traits::BYTE_COMPILED
        | tcl_registry::Traits::READS_BEFORE_WRITE
        | tcl_registry::Traits::FIRST_ARG_VARNAME
        | tcl_registry::Traits::UNCONDITIONAL_VARIABLE_WRITE;
    assert_eq!(CONDITIONAL_LIST_APPEND_TRAITS, original);
    for version in TclVersion::ALL {
        let profile =
            tcl_registry::model::ingress::resolve_known_environment(version.dialect_profile_name())
                .unwrap()
                .unit_profile();
        let registry = CommandRegistry::build_default().project_for_profile(profile);
        assert_eq!(
            registry.get("lappend").unwrap().traits,
            original,
            "{version:?}"
        );
    }
}

#[test]
fn installed_append_descriptor_matches_private_mutation_fixture() {
    super::install_surfaces();
    let registry = CommandRegistry::build_default();
    let spec = registry.get("lappend").unwrap();
    assert_eq!(spec.arity, tcl_registry::Arity::at_least(1));
    assert_eq!(spec.traits, CONDITIONAL_LIST_APPEND_TRAITS);
    assert_eq!(spec.arg_roles, &[(0, tcl_registry::ArgRole::VarWrite)]);
    assert_eq!(spec.assigns_variable_at, Some(0));
    assert_eq!(
        spec.safe_on_uninit,
        Some(tcl_dialect::model::SpecSurface::ALL_TCL_AND_IRULES)
    );
    assert_eq!(spec.return_type, Some(TclType::List));
    assert_eq!(
        spec.var_elements_effect,
        Some(tcl_registry::VarElementsEffect::AppendsListElements { values_from: 1 })
    );
    assert_eq!(
        spec.native_lowering,
        Some(
            tcl_registry::native_lowering::NativeLowering::CellReadModifyWrite(
                tcl_registry::native_lowering::CellUpdate::ListAppend
            )
        )
    );
    assert_eq!(
        spec.native_compilation,
        Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::VariableAppend(
                tcl_registry::native_compilation::NativeAppendKind::List
            ),
            operation: tcl_registry::SemanticOperationId::StructuredLowering(
                tcl_registry::hooks::LoweringHookId::AppendOrLappend
            ),
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        })
    );
    assert_eq!(
        spec.successful_handler,
        Some(tcl_registry::native_compilation::SuccessfulHandlerSpec::VariableOperands)
    );
    assert_eq!(
        spec.representation_effect,
        Some(tcl_registry::RepresentationEffect::copy_on_write_container(
            0, 2
        ))
    );
    assert_eq!(spec.side_effects.lower_bound(), tcl_registry::value_transfer::conditional_list_append::CONDITIONAL_LIST_APPEND_LEGACY_EFFECTS);
    assert!(spec.world_effects.is_unknown());
    assert!(spec.state_transitions.is_unknown());
}
