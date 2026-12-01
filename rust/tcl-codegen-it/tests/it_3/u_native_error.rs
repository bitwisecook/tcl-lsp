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
use std::collections::{HashMap, HashSet};
#[allow(unused_imports)]
use tcl_codegen::codegen::{CodegenCtx, Op, Operand};
#[allow(unused_imports)]
use tcl_compiler::expr_ast::ExprNode;
#[allow(unused_imports)]
use tcl_lexer::{LexerConfig, Span};
#[allow(unused_imports)]
use tcl_registry::CommandRegistry;

#[test]
fn original_error_emission_matches_native_options_and_local_order() {
    crate::install_surfaces();
    let sources = [
        b"error BODY".as_slice(),
        b"error [set message BODY] [set info STACK]",
        b"error [set message BODY] [set info STACK] [set code {FOO BAR}]",
        b"error {*}{BODY STACK {FOO BAR}}",
    ];
    for (profile, rows) in [
        (
            "tcl8.6",
            include_str!("../../../tcl-registry/tests/data/native_error_compilation/8.6.tsv"),
        ),
        (
            "tcl9.0",
            include_str!("../../../tcl-registry/tests/data/native_error_compilation/9.0.tsv"),
        ),
        (
            "tcl9.1",
            include_str!("../../../tcl-registry/tests/data/native_error_compilation/9.1.tsv"),
        ),
    ] {
        for (index, source) in sources.iter().enumerate() {
            let context =
                crate::compiled::proc_body(profile, "", std::str::from_utf8(source).unwrap());
            let row = tcl_test_support::fixture::tsv_fields(rows.lines().nth(index + 1).unwrap())
                .collect::<Vec<_>>();
            let names = context
                .lvt
                .native_slot_names()
                .into_iter()
                .flatten()
                .map(|name| name.as_bytes().to_vec())
                .collect::<Vec<_>>();
            assert_eq!(
                names,
                row[3]
                    .split_whitespace()
                    .map(|name| name.as_bytes().to_vec())
                    .collect::<Vec<_>>()
            );
            let native_dict_count = row[4]
                .split_whitespace()
                .filter(|op| *op == "dictPut")
                .count();
            assert_eq!(
                context
                    .instructions
                    .iter()
                    .filter(|instruction| instruction.op == Op::DICT_PUT)
                    .count(),
                native_dict_count
            );
            let finish = context
                .instructions
                .iter()
                .find(|instruction| instruction.op == Op::RETURN_IMM)
                .unwrap();
            assert_eq!(finish.operands, [Operand::Imm(1), Operand::Imm(0)]);
            assert!(finish.error_stack_context.is_some());
        }
    }
}

#[test]
fn original_error_registration_is_absent_before_c86() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5"] {
        let context = crate::compiled::proc_body(profile, "", "error BODY");
        assert!(
            context
                .instructions
                .iter()
                .all(|instruction| instruction.op != Op::RETURN_IMM)
        );
    }
}
