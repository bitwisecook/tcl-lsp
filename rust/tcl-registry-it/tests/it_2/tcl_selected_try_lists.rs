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

use tcl_registry::registry::{TryClauseKind, selected_try_control_invocation};

#[test]
fn selected_literal_list_values_do_not_repeat_source_substitution_checks() {
    super::install_surfaces();
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
    let values = [
        "body",
        "trap",
        "$literal [inert]",
        "$message [options]",
        "handler",
    ];
    let words = values.map(tcl_registry::InvocationWord::Literal);
    let arguments = tcl_registry::InvocationArguments::structured(&words).with_dialect(dialect);
    let selected = selected_try_control_invocation(arguments, 0).expect("closed literal values");
    assert_eq!(selected.clauses.len(), 1);
    assert_eq!(selected.clauses[0].kind, TryClauseKind::Trap);
    assert!(
        selected_try_control_invocation(
            tcl_registry::InvocationArguments::literals(&values).with_dialect(dialect),
            0,
        )
        .is_none()
    );
    let dynamic = [
        tcl_registry::InvocationWord::Literal("body"),
        tcl_registry::InvocationWord::Literal("trap"),
        tcl_registry::InvocationWord::Dynamic,
        tcl_registry::InvocationWord::Literal("m o"),
        tcl_registry::InvocationWord::Literal("handler"),
    ];
    assert!(
        selected_try_control_invocation(
            tcl_registry::InvocationArguments::structured(&dynamic).with_dialect(dialect),
            0
        )
        .is_none()
    );
    assert!(
        selected_try_control_invocation(tcl_registry::InvocationArguments::structured(&words), 0)
            .is_none()
    );
}

#[test]
fn selected_try_lists_obey_the_supplied_strict_or_lenient_grammar() {
    super::install_surfaces();
    let mut dialect =
        tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
    let words = [
        tcl_registry::InvocationWord::Literal("body"),
        tcl_registry::InvocationWord::Literal("trap"),
        tcl_registry::InvocationWord::Literal("{unfinished"),
        tcl_registry::InvocationWord::Literal("m o"),
        tcl_registry::InvocationWord::Literal("handler"),
    ];
    assert!(
        selected_try_control_invocation(
            tcl_registry::InvocationArguments::structured(&words).with_dialect(dialect),
            0
        )
        .is_none()
    );
    dialect.lexer_grammar.list_parse = tcl_dialect::ListParse::Lenient;
    assert!(
        selected_try_control_invocation(
            tcl_registry::InvocationArguments::structured(&words).with_dialect(dialect),
            0
        )
        .is_some()
    );
    let overfull = [
        tcl_registry::InvocationWord::Literal("body"),
        tcl_registry::InvocationWord::Literal("on"),
        tcl_registry::InvocationWord::Literal("error"),
        tcl_registry::InvocationWord::Literal("a b c"),
        tcl_registry::InvocationWord::Literal("handler"),
    ];
    assert!(
        selected_try_control_invocation(
            tcl_registry::InvocationArguments::structured(&overfull).with_dialect(dialect),
            0
        )
        .is_none()
    );
}
