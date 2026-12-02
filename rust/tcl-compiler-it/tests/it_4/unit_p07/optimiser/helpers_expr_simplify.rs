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
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::sccp::BuiltinFoldInputs; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::optimiser::helpers::expr_simplify::*;

/// A rewrite's fold inputs with no module mutations and no dialect.
fn folds() -> BuiltinFoldInputs<'static> {
    static TRUSTED: std::sync::LazyLock<tcl_compiler::command_binding::ModuleCommandMutations> =
        std::sync::LazyLock::new(tcl_compiler::command_binding::ModuleCommandMutations::default);
    BuiltinFoldInputs {
        source_metadata_input: None,
        registry: tcl_registry::default_registry().facts(),
        mutations: &TRUSTED,
        dialect: None,
        defining_class: None,
        registry_engine: false,
        trust: tcl_compiler::sccp::FoldTrust::WholeModule,
        proven_pure_parameters: false,
    }
}

// try_fold_expr

#[test]
fn fold_integer_arithmetic() {
    crate::install_surfaces();
    assert_eq!(try_fold_expr("1 + 2", folds()).as_deref(), Some("3"));
    assert_eq!(try_fold_expr("10 * 5", folds()).as_deref(), Some("50"));
    assert_eq!(try_fold_expr("100 / 4", folds()).as_deref(), Some("25"));
}

#[test]
fn fold_comparison_to_bool_literal() {
    crate::install_surfaces();
    assert_eq!(try_fold_expr("1 < 2", folds()).as_deref(), Some("1"));
    assert_eq!(try_fold_expr("3 == 3", folds()).as_deref(), Some("1"));
    assert_eq!(try_fold_expr("5 > 10", folds()).as_deref(), Some("0"));
}

#[test]
fn fold_returns_none_for_var_expressions() {
    crate::install_surfaces();
    assert!(try_fold_expr("$x + 1", folds()).is_none());
    assert!(try_fold_expr("[cmd]", folds()).is_none());
}

#[test]
fn fold_returns_none_when_already_literal() {
    crate::install_surfaces();
    // "42" folds to "42" — no change, None.
    assert!(try_fold_expr("42", folds()).is_none());
}

#[test]
fn fold_empty_expression() {
    crate::install_surfaces();
    assert!(try_fold_expr("", folds()).is_none());
    assert!(try_fold_expr("   ", folds()).is_none());
}
