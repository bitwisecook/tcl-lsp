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

use tcl_native_model::InvocationDialect;
use tcl_registry::list_object_methods::*;
use tcl_registry::native_compilation::NativeCompilationGuard;
use tcl_registry::native_compilation::NativeCompilationSelection;
use tcl_registry::{InvocationArguments, InvocationFacts, SemanticOperationId};
use tcl_registry::{InvocationWord, InvocationWords};

fn selected(
    head: &'static str,
    operands: &[InvocationWord<'_>],
    environment: &str,
) -> (InvocationFacts, InvocationDialect) {
    let context = tcl_registry::model::ingress::static_context_for(environment);
    let dialect = InvocationDialect::of_profile(
        tcl_registry::model::ingress::resolve_environment(environment).unit_profile(),
    );
    let words =
        InvocationWords::structured(InvocationWord::Literal(head), operands).with_dialect(dialect);
    let facts = context
        .commands()
        .resolve_structured_invocation(words, dialect.authoring_query())
        .resolved()
        .expect("selected native descriptor")
        .facts();
    (facts, dialect)
}

fn abstract_requirements(
    protocol: NativeListObjectProtocol,
) -> (Vec<NativeListMethodRequirement>, bool) {
    let NativeListObjectProtocol::Abstract {
        requirements,
        unresolved,
    } = protocol
    else {
        panic!("expected selected C9 object protocol");
    };
    (requirements, unresolved)
}

#[test]
fn custom_scalar_conversion_requirements_apply_before_zero_trip_on_every_engine() {
    super::install_surfaces();
    let operands = [
        InvocationWord::Literal("x"),
        InvocationWord::Dynamic,
        InvocationWord::Literal(""),
    ];
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let (facts, dialect) = selected("foreach", &operands, environment);
        let protocol = facts
            .native_list_method_requirements(
                InvocationArguments::structured(&operands).with_dialect(dialect),
                NativeCompilationSelection::Generic,
                &[],
            )
            .unwrap();
        let (requirements, unresolved) = match protocol {
            NativeListObjectProtocol::Abstract {
                requirements,
                unresolved,
            }
            | NativeListObjectProtocol::Conversion {
                requirements,
                unresolved,
            } => (requirements, unresolved),
            other => panic!("{environment}: {other:?}"),
        };
        assert!(!unresolved);
        assert!(
            requirements
                .iter()
                .any(|item| item.argument == 1 && item.method == NativeListMethod::Length)
        );
        assert!(
            requirements
                .iter()
                .any(|item| item.argument == 0 && item.method == NativeListMethod::StringAccess)
        );
    }
}

#[test]
fn native_method_footprint_requires_actual_family_operation_and_cardinality() {
    super::install_surfaces();
    let operands = [InvocationWord::Dynamic];
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let (mut facts, dialect) = selected("llength", &operands, environment);
        let args = InvocationArguments::structured(&operands).with_dialect(dialect);
        let protocol =
            facts.native_list_method_requirements(args, NativeCompilationSelection::Generic, &[]);
        if dialect
            .tcl_version
            .is_some_and(|version| version >= tcl_dialect::TclVersion::V9_0)
        {
            assert_eq!(
                protocol,
                Some(NativeListObjectProtocol::Abstract {
                    requirements: vec![NativeListMethodRequirement {
                        argument: 0,
                        method: NativeListMethod::Length
                    }],
                    unresolved: false,
                })
            );
        } else {
            assert_eq!(
                protocol,
                Some(NativeListObjectProtocol::Conversion {
                    requirements: vec![NativeListMethodRequirement {
                        argument: 0,
                        method: NativeListMethod::Length
                    }],
                    unresolved: false,
                })
            );
        }
        assert_eq!(
            facts.native_list_method_requirements(
                InvocationArguments::structured(&operands),
                NativeCompilationSelection::Generic,
                &[]
            ),
            Some(NativeListObjectProtocol::Unknown)
        );
        facts.operation = SemanticOperationId::Invoke;
        assert_eq!(
            facts.native_list_method_requirements(args, NativeCompilationSelection::Generic, &[]),
            None
        );
    }
    let (facts, dialect) = selected("llength", &operands, "tcl9.1");
    let expanded = [InvocationWord::Expanded];
    assert_eq!(
        facts.native_list_method_requirements(
            InvocationArguments::structured(&expanded).with_dialect(dialect),
            NativeCompilationSelection::Generic,
            &[]
        ),
        Some(NativeListObjectProtocol::Unknown)
    );
}

#[test]
fn range_and_index_method_footprints_keep_compiler_and_nested_residuals() {
    super::install_surfaces();
    use NativeListMethod::{Duplicate, Elements, Index, Length, Slice};
    let operands = [
        InvocationWord::Dynamic,
        InvocationWord::Literal("0"),
        InvocationWord::Literal("1"),
    ];
    let (facts, dialect) = selected("lrange", &operands, "tcl9.1");
    let args = InvocationArguments::structured(&operands).with_dialect(dialect);
    let (generic, unresolved) = abstract_requirements(
        facts
            .native_list_method_requirements(args, NativeCompilationSelection::Generic, &[])
            .unwrap(),
    );
    assert!(!unresolved);
    assert_eq!(
        generic.iter().map(|item| item.method).collect::<Vec<_>>(),
        [
            NativeListMethod::StringAccess,
            NativeListMethod::StringAccess,
            Length,
            Slice
        ]
    );
    let (compiled, _) = abstract_requirements(
        facts
            .native_list_method_requirements(
                args,
                NativeCompilationSelection::Inline {
                    operation: facts.operation,
                    guard: NativeCompilationGuard::BeforeArguments,
                },
                &[],
            )
            .unwrap(),
    );
    assert!(compiled.iter().any(|item| item.method == Elements));

    for (index, nested) in [
        (InvocationWord::Literal("0"), false),
        (InvocationWord::Literal("0 1"), true),
        (InvocationWord::Dynamic, true),
    ] {
        let values = [InvocationWord::Dynamic, index];
        let (facts, dialect) = selected("lindex", &values, "tcl9.1");
        let (requirements, residual) = abstract_requirements(
            facts
                .native_list_method_requirements(
                    InvocationArguments::structured(&values).with_dialect(dialect),
                    NativeCompilationSelection::Generic,
                    &[],
                )
                .unwrap(),
        );
        assert_eq!(residual, nested);
        assert!(
            requirements
                .iter()
                .any(|item| item.argument == 0 && item.method == Index)
        );
        assert_eq!(
            requirements
                .iter()
                .any(|item| item.argument == 1 && item.method == Duplicate),
            nested
        );
    }
}

#[test]
fn foreach_runtime_requirements_do_not_fabricate_compiled_variable_list_objects() {
    super::install_surfaces();
    use NativeListMethod::{Duplicate, Elements, Index, Length};
    let operands = [
        InvocationWord::Literal("x"),
        InvocationWord::Dynamic,
        InvocationWord::Literal(""),
    ];
    let (facts, dialect) = selected("foreach", &operands, "tcl9.1");
    let args = InvocationArguments::structured(&operands).with_dialect(dialect);
    let (generic, residual) = abstract_requirements(
        facts
            .native_list_method_requirements(args, NativeCompilationSelection::Generic, &[])
            .unwrap(),
    );
    assert!(!residual);
    assert_eq!(
        generic
            .iter()
            .filter(|item| item.argument == 0)
            .map(|item| item.method)
            .collect::<Vec<_>>(),
        [Duplicate, Length, Elements, NativeListMethod::StringAccess]
    );
    let (compiled, residual) = abstract_requirements(
        facts
            .native_list_method_requirements(
                args,
                NativeCompilationSelection::Inline {
                    operation: facts.operation,
                    guard: NativeCompilationGuard::BeforeArguments,
                },
                &[],
            )
            .unwrap(),
    );
    assert!(!residual);
    assert!(compiled.iter().all(|item| item.argument == 1));
    assert_eq!(
        compiled.iter().map(|item| item.method).collect::<Vec<_>>(),
        [Duplicate, Length, Index, Elements]
    );
    let (_, residual) = abstract_requirements(
        facts
            .native_list_method_requirements(args, NativeCompilationSelection::Unknown, &[])
            .unwrap(),
    );
    assert!(residual);
}

#[test]
fn native_numeric_index_object_proof_closes_only_its_own_grouped_path() {
    super::install_surfaces();
    let operands = [InvocationWord::Dynamic, InvocationWord::Dynamic];
    let (facts, dialect) = selected("lindex", &operands, "tcl9.1");
    let arguments = InvocationArguments::structured(&operands).with_dialect(dialect);
    for (proved, residual) in [(&[1][..], false), (&[0][..], true), (&[][..], true)] {
        let (requirements, unresolved) = abstract_requirements(
            facts
                .native_list_method_requirements(
                    arguments,
                    NativeCompilationSelection::Generic,
                    proved,
                )
                .unwrap(),
        );
        assert_eq!(unresolved, residual);
        assert_eq!(requirements.iter().any(|item| item.argument == 1), residual);
    }
    for method in [
        NativeListMethod::Duplicate,
        NativeListMethod::Length,
        NativeListMethod::Index,
        NativeListMethod::Slice,
        NativeListMethod::Elements,
    ] {
        assert!(
            tcl_registry::native_result::NativeListMethodProvider::ArithmeticSequence
                .world_is_closed_for(method)
        );
    }
}
