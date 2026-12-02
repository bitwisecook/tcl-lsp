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

//! Native math-function dispatch: how an engine finds a function named in an
//! expression, selected from the engine axes alone.

use tcl_dialect::TclVersion;

/// Fixed native functions measured in the current math-enabled Jim build.
/// An unmeasured Jim release never inherits C Tcl's open math command table.
#[must_use]
pub fn jim_fixed_math_function_names(
    dialect: crate::InvocationDialect,
) -> Option<&'static [&'static str]> {
    dialect
        .core_point
        .is_some_and(|point| point.release() == tcl_dialect::model::Release::JIM_0_84)
        .then_some(tcl_syntax::expr::mathfunc::jim_fixed_function_names())
}

/// Native lookup protocol for reached expression function calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeMathFunctionDispatch {
    /// Actual interpreter-owned registration table; command names cannot replace it.
    FixedTable,
    /// Namespace-relative Tcl command lookup after evaluating function operands.
    CommandTable,
}

/// Select the native protocol from actual engine axes, independently of the
/// assistance catalogue. Unknown engines and unmeasured Jim releases abstain.
#[must_use]
pub fn native_function_dispatch(
    dialect: crate::InvocationDialect,
) -> Option<NativeMathFunctionDispatch> {
    use tcl_dialect::model::Family;
    match dialect.family()? {
        Family::Tcl => dialect.tcl_version.map(|version| {
            if version == TclVersion::V8_4 {
                NativeMathFunctionDispatch::FixedTable
            } else {
                NativeMathFunctionDispatch::CommandTable
            }
        }),
        Family::Jim => {
            jim_fixed_math_function_names(dialect).map(|_| NativeMathFunctionDispatch::FixedTable)
        }
        _ => None,
    }
}

/// Select the numeric implementation independently of function lookup.
/// Unknown native policies never silently acquire C math semantics.
#[must_use]
pub fn native_math_protocol(
    dialect: crate::InvocationDialect,
) -> Option<tcl_syntax::expr::mathfunc::NativeMathProtocol> {
    use tcl_syntax::expr::mathfunc::NativeMathProtocol;
    if dialect.family() == Some(tcl_dialect::model::Family::Jim) {
        return jim_fixed_math_function_names(dialect).map(|_| NativeMathProtocol::Jim084);
    }
    dialect.tcl_version.map(|_| NativeMathProtocol::Tcl)
}
