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

use tcl_compiler::compilation_unit::CompilationUnit;

/// Only a complete literal store before the sink makes `eval $x` clean;
/// any unknown write, alias, conditional or nested store keeps the root
/// script value tainted.
#[test]
fn root_source_versions_stay_unknown_and_only_complete_literal_coverage_is_clean() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for (text, literal) in [
        ("set x SAFE; eval $x", true),
        ("set x SAFE; set z OTHER; eval $x", true),
        ("set x SAFE; set x $y; eval $x", false),
        ("set x SAFE; set x $a(k); eval $x", false),
        ("set x SAFE; unknown_writer; eval $x", false),
        ("set x SAFE; upvar #0 y x; eval $x", false),
        ("set x SAFE; if {$condition} {set x $y}; eval $x", false),
        ("set x SAFE; eval $x [set x $y]", false),
    ] {
        let unit = CompilationUnit::build_for(text, registry.facts(), false);
        let codes = crate::unit_p09::taint::taint_codes(&unit, registry);
        assert_eq!(codes.is_empty(), literal, "{text}: {codes:?}");
    }
}

/// Replacing the unknown middle store with a copy of the literal one does
/// not make the sink clean: the edited SSA no longer matches its source.
#[test]
fn removing_an_unknown_middle_statement_cannot_create_literal_source_coverage() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let unit = CompilationUnit::build_for("set x SAFE; set x $y; eval $x", registry.facts(), false);
    assert_ne!(
        crate::unit_p09::taint::taint_codes(&unit, registry),
        [] as [tcl_core_types::DiagCode; 0]
    );
    let mut altered = unit.clone();
    let statements = altered
        .top_level
        .ssa
        .blocks
        .values_mut()
        .flat_map(|block| block.statements.iter_mut())
        .collect::<Vec<_>>();
    let first = statements
        .iter()
        .find(|statement| {
            statement
                .statement
                .tokens()
                .is_some_and(|tokens| tokens.argv_texts == ["set", "x", "SAFE"])
        })
        .expect("the literal store")
        .statement
        .clone();
    let mut replaced = false;
    for statement in statements {
        if statement
            .statement
            .tokens()
            .is_some_and(|tokens| tokens.argv_texts == ["set", "x", "$y"])
        {
            statement.statement = first.clone();
            replaced = true;
        }
    }
    assert!(replaced);
    assert!(
        !crate::unit_p09::taint::taint_codes(&altered, registry).is_empty(),
        "an edited middle store cannot certify literal coverage"
    );
}
