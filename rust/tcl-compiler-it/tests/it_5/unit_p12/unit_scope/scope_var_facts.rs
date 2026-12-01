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

//! Literal-value facts for a scope's variables: unknown writes, computed names and scope aliases.

use super::*;

/// The literal the only caller passes to `::helper` when `p` dispatches
/// through a variable, through the public caller-evidence scan: a scope
/// variable fact that holds one literal value names the callee exactly.
fn dispatched_literal(body: &str) -> Option<String> {
    let source = format!("proc helper {{mode}} {{return $mode}}\nproc p {{n}} {{\n{body}\n}}\n");
    uniform(&evidence(&source), "::helper", 0)
}

#[test]
fn scope_var_facts_separate_literal_from_unknown_writes() {
    crate::install_surfaces();
    // A literal write: the dispatch through `$a` reaches `::helper` with ONE.
    assert_eq!(
        dispatched_literal("set a helper\n$a ONE").as_deref(),
        Some("ONE")
    );
    // An unknown write makes the dispatch unreadable too.
    assert_eq!(dispatched_literal("set b [gets stdin]\n$b ONE"), None);
}

#[test]
fn a_write_through_a_computed_variable_name_poisons_the_whole_scope() {
    crate::install_surfaces();
    assert_eq!(dispatched_literal("set a helper\nset $n two\n$a ONE"), None);
}

#[test]
fn a_scope_alias_declaration_makes_the_aliased_name_unknown() {
    crate::install_surfaces();
    // `global cmd` binds an outer variable any other body may write.
    assert_eq!(
        dispatched_literal("global cmd\nset other one\n$cmd ONE"),
        None
    );
}
