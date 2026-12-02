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
use tcl_registry::native_rmw::NativeIncrementAmountEmbedding as _;
use tcl_registry::native_rmw::*;

#[test]
fn increment_object_hooks_retain_actual_conversion_schedule() {
    use tcl_registry::native_compilation::{
        NativeCompilationGuard, NativeCompilationSelection as Selection,
        NativeCompilationWordShape as Shape,
    };
    use tcl_registry::{InvocationArguments, InvocationWord, InvocationWords};
    crate::install_surfaces();
    let operands = [InvocationWord::Literal("input"), InvocationWord::Dynamic];
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let context = tcl_registry::model::ingress::static_context_for(environment);
        let dialect = InvocationDialect::of_profile(context.commands().profile().unwrap());
        let words = InvocationWords::structured(InvocationWord::Literal("incr"), &operands)
            .with_dialect(dialect);
        let facts = context
            .commands()
            .resolve_structured_invocation(words, dialect.authoring_query())
            .resolved()
            .unwrap()
            .facts();
        let protocol = facts.increment_object_protocol(words.arguments()).unwrap();
        let mut conflict = dialect;
        conflict.core_point = Some(if environment == "jim" {
            tcl_dialect::model::DialectPoint::for_tcl_version(tcl_dialect::TclVersion::V9_1)
        } else {
            tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84)
        });
        assert!(
            facts
                .increment_object_protocol(
                    InvocationArguments::structured(&operands).with_dialect(conflict),
                )
                .is_none()
        );
        assert_eq!(protocol.amount_argument(), Some(1));
        let immediate = [
            InvocationWord::Literal("input"),
            InvocationWord::Literal("1"),
        ];
        let immediate = InvocationArguments::structured(&immediate).with_dialect(dialect);
        let inline = Selection::Inline {
            operation: facts.operation,
            guard: if environment == "tcl8.4" {
                NativeCompilationGuard::ChunkEntry
            } else {
                NativeCompilationGuard::BeforeArguments
            },
        };
        assert_eq!(
            protocol.embeds_amount(immediate, inline, Shape::Literal),
            environment != "jim"
        );
        assert!(!protocol.embeds_amount(immediate, Selection::Generic, Shape::Literal));
        assert!(!protocol.embeds_amount(immediate, inline, Shape::Substituted));
        assert!(!protocol.embeds_amount(
            immediate,
            Selection::Inline {
                operation: tcl_registry::SemanticOperationId::Invoke,
                guard: NativeCompilationGuard::BeforeArguments,
            },
            Shape::Literal,
        ));
        let large = [
            InvocationWord::Literal("input"),
            InvocationWord::Literal("128"),
        ];
        assert!(!protocol.embeds_amount(
            InvocationArguments::structured(&large).with_dialect(dialect),
            inline,
            Shape::Literal,
        ));
        assert_eq!(
            protocol.amount_validation(),
            if matches!(environment, "tcl8.4" | "jim") {
                NativeRmwAmountValidation::BeforeRead
            } else {
                NativeRmwAmountValidation::AfterRead
            }
        );
        assert!(
            facts
                .increment_object_protocol(InvocationArguments::structured(&operands))
                .is_none()
        );
        let mut unrelated = facts.clone();
        unrelated.native_result = None;
        assert!(
            unrelated
                .increment_object_protocol(words.arguments())
                .is_none()
        );
        let expanded = [InvocationWord::Expanded];
        assert!(
            facts
                .increment_object_protocol(
                    InvocationArguments::structured(&expanded).with_dialect(dialect)
                )
                .is_none()
        );
    }
}
