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

//! `tcl_compiler::lowering::structured`'s moved tests (item 264a, package P08).

#![allow(unused_imports)]
pub(crate) use super::*;
pub(crate) use std::borrow::Cow;
pub(crate) use tcl_compiler::command_binding::ExecutedScriptWords;
pub(crate) use tcl_compiler::command_binding::ir::{
    ForeachIterator, HandlerMatch, IfClause, SwitchArm, SwitchMode, TryHandler,
};
pub(crate) use tcl_compiler::expr_parser::parse_expr_for_profile_with_lexer_config;
pub(crate) use tcl_lexer::{Span, Token};
pub(crate) use tcl_registry::arg_role::ArgRole;
pub(crate) use tcl_registry::spec::CaseListSpec;
pub(crate) use tcl_registry::{
    ClauseAbstention, ClausePlan, ClauseRowId, ClauseShapeError, ClauseTiming,
};
pub(crate) use tcl_syntax::expr::ExprNode;

mod control_receiver_data_tests;
mod original_body_word_caller_tests;
mod original_dict_name_tests;
mod retained_expression_lexer_configuration_tests;
mod switch_span_tests;
mod tests;
