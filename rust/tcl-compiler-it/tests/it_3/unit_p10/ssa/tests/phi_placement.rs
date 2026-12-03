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

//! Rewritten from `tcl-compiler/src/ssa/tests/phi_placement.rs` (item 264a).
//! The originals called the private `compute_idom`,
//! `compute_dominance_frontier` and `compute_phi_vars`; these read where
//! the public `build_ssa` places phis.

use super::*;
use tcl_compiler::command_binding::ir::Statement;

/// The names that get a phi in each block of `func`'s SSA.
fn phi_names(func: &tcl_compiler::command_binding::cfg::Function) -> HashMap<BlockId, Vec<String>> {
    let ssa = build_ssa(func, CommandRegistry::build_default().facts());
    ssa.blocks
        .iter()
        .map(|(&block, data)| {
            (
                block,
                data.phis
                    .iter()
                    .map(|phi| ssa.var_name(phi.name).to_owned())
                    .collect(),
            )
        })
        .collect()
}

fn assign(span: Span, name: &str, value: &str) -> Statement {
    Statement::AssignConst {
        span,
        name: name.into(),
        name_braced: false,
        value: value.into(),
        value_span: None,
    }
}

#[test]
fn phi_vars_diamond_with_defs() {
    crate::install_surfaces();
    // x defined in both then and else → phi needed at end
    let mut func = diamond_cfg();
    let entry = func.entry;
    let (then, els, end) = (
        id_of(&func, "then"),
        id_of(&func, "else"),
        id_of(&func, "end"),
    );
    func.blocks
        .get_mut(&then)
        .unwrap()
        .statements
        .push(assign(Span::new(10, 20), "x", "1"));
    func.blocks
        .get_mut(&els)
        .unwrap()
        .statements
        .push(assign(Span::new(30, 40), "x", "2"));
    let phi = phi_names(&func);
    assert!(
        phi[&end].iter().any(|name| name == "x"),
        "x should need a phi at 'end'"
    );
    assert!(
        !phi[&entry].iter().any(|name| name == "x"),
        "x should not need a phi at entry"
    );
}

#[test]
fn phi_vars_single_def_no_phi() {
    crate::install_surfaces();
    // x defined only in entry → no phi needed anywhere
    let mut func = diamond_cfg();
    let entry = func.entry;
    func.blocks
        .get_mut(&entry)
        .unwrap()
        .statements
        .push(assign(Span::new(0, 10), "x", "1"));
    for names in phi_names(&func).values() {
        assert!(
            !names.iter().any(|name| name == "x"),
            "x should not need a phi anywhere"
        );
    }
}

#[test]
fn phi_vars_loop_def() {
    crate::install_surfaces();
    // i defined in entry and body → phi at header
    let mut func = loop_cfg();
    let entry = func.entry;
    let (header, body) = (id_of(&func, "header"), id_of(&func, "body"));
    func.blocks
        .get_mut(&entry)
        .unwrap()
        .statements
        .push(assign(Span::new(0, 10), "i", "0"));
    func.blocks
        .get_mut(&body)
        .unwrap()
        .statements
        .push(Statement::Incr {
            span: Span::new(30, 40),
            name: "i".into(),
            name_braced: false,
            amount: None,
            amount_braced: false,
            safe_on_uninit: false,
        });
    let phi = phi_names(&func);
    assert!(
        phi[&header].iter().any(|name| name == "i"),
        "i should need a phi at 'header'"
    );
}

#[test]
fn phi_vars_no_defs_no_phis() {
    crate::install_surfaces();
    for names in phi_names(&diamond_cfg()).values() {
        assert_eq!(names.len(), 0, "no defs → no phis");
    }
}
