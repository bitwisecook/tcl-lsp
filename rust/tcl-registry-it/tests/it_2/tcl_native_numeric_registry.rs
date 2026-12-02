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
use tcl_native_model::InvocationDialect;
use tcl_registry::native_compilation::{
    NativeCompilationGuard, NativeCompilationSelection, NativeCompilationWordShape,
};
use tcl_registry::native_numeric_conversion::NativeNumericOperandClass;
use tcl_registry::{CommandRegistry, InvocationWord, InvocationWords, TclType};
const VERSIONS: [TclVersion; 5] = [
    TclVersion::V8_4,
    TclVersion::V8_5,
    TclVersion::V8_6,
    TclVersion::V9_0,
    TclVersion::V9_1,
];

#[test]
fn index_conversion_keeps_grouped_objects_and_immediate_indices_separate() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for version in VERSIONS {
        let dialect = InvocationDialect::for_version(version);
        for (head, values, index) in [
            (
                "lindex",
                vec![InvocationWord::Literal("a b"), InvocationWord::Dynamic],
                1,
            ),
            (
                "lrange",
                vec![
                    InvocationWord::Literal("a b"),
                    InvocationWord::Dynamic,
                    InvocationWord::Literal("1"),
                ],
                1,
            ),
        ] {
            let words = InvocationWords::structured(InvocationWord::Literal(head), &values)
                .with_dialect(dialect);
            let facts = registry
                .resolve_structured_invocation(words, dialect.authoring_query())
                .resolved()
                .unwrap()
                .facts();
            let production = facts
                .integer_index_operand_conversion(
                    words.arguments(),
                    NativeCompilationSelection::Generic,
                    index,
                    NativeCompilationWordShape::Substituted,
                )
                .unwrap();
            assert_eq!(production.requires_non_list_input(), head == "lindex");
            assert_eq!(production.tcl_version(), version);
            assert_eq!(
                production
                    .with_original_cache_class(NativeNumericOperandClass::Double)
                    .category(),
                TclType::Int,
                "actual normal integer-index continuation is a separate stage"
            );
            let inline = NativeCompilationSelection::Inline {
                operation: facts.operation,
                guard: if version == TclVersion::V8_4 {
                    NativeCompilationGuard::ChunkEntry
                } else {
                    NativeCompilationGuard::BeforeArguments
                },
            };
            for shape in [
                NativeCompilationWordShape::Literal,
                NativeCompilationWordShape::BracedLiteral,
                NativeCompilationWordShape::QuotedLiteral,
                NativeCompilationWordShape::Opaque,
            ] {
                assert!(
                    facts
                        .integer_index_operand_conversion(words.arguments(), inline, index, shape)
                        .is_none()
                );
            }
            assert!(
                facts
                    .integer_index_operand_conversion(
                        words.arguments(),
                        NativeCompilationSelection::Unknown,
                        index,
                        NativeCompilationWordShape::Substituted
                    )
                    .is_none()
            );
            assert!(
                facts
                    .integer_index_operand_conversion(
                        words.arguments(),
                        NativeCompilationSelection::Generic,
                        0,
                        NativeCompilationWordShape::Substituted
                    )
                    .is_none()
            );
        }
    }
}

#[test]
fn jim_index_conversion_declines_c_numeric_operand_production() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let context = tcl_registry::model::ingress::static_context_for("jim");
    let dialect = InvocationDialect::of_profile(context.commands().profile().unwrap());
    let values = [InvocationWord::Literal("a b"), InvocationWord::Dynamic];
    let words = InvocationWords::structured(InvocationWord::Literal("lindex"), &values)
        .with_dialect(dialect);
    let facts = registry
        .resolve_structured_invocation(words, dialect.authoring_query())
        .resolved()
        .unwrap()
        .facts();
    assert!(
        facts
            .integer_index_operand_conversion(
                words.arguments(),
                NativeCompilationSelection::Generic,
                1,
                NativeCompilationWordShape::Substituted
            )
            .is_none()
    );
}
