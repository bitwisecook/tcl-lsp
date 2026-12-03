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

//! Moved from `tcl-compiler/src/lattice_rebase.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::ir::Statement;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::interprocedural::test_body_identity::fixture_id;
use tcl_compiler::lowering::lower_to_ir;
use tcl_ir::rebase::*;
use tcl_registry::CommandRegistry;
use tcl_source::words::WordExpr;
use tcl_source::words::WordPart;

#[test]
fn rebase_shifts_structured_word_sites() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut module = lower_to_ir("puts prefix-$name-[clock seconds]", registry.facts());
    let Statement::Call {
        tokens: Some(tokens),
        ..
    } = &module.top_level.statements[0]
    else {
        panic!("lowered puts call should retain command tokens");
    };
    let before_word = tokens.words()[1].source().span;
    let WordExpr::Template { parts, .. } = &tokens.words()[1] else {
        panic!("compound word should retain its template shape");
    };
    let before_part = match &parts[1] {
        WordPart::Variable { source, .. } => source.span,
        _ => panic!("second part should be the variable substitution"),
    };

    rebase_script(&mut module.top_level, 37);
    let Statement::Call {
        tokens: Some(tokens),
        ..
    } = &module.top_level.statements[0]
    else {
        panic!("rebased call should retain command tokens");
    };
    assert_eq!(
        tokens.words()[1].source().span.start(),
        before_word.start() + 37
    );
    let WordExpr::Template { parts, .. } = &tokens.words()[1] else {
        panic!("rebased word should retain template shape");
    };
    let WordPart::Variable { source, .. } = &parts[1] else {
        panic!("rebased second part should remain a variable substitution");
    };
    assert_eq!(source.span.start(), before_part.start() + 37);
}

#[test]
fn source_faithful_rebasing_preserves_instances_and_round_trips() {
    crate::install_surfaces();
    let reg = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let src = "proc a {x} {\n    set y $x\n    if {$y > 1} { puts hi } else { puts lo }\n    \
               foreach i {1 2 3} { incr y $i }\n    return $y\n}\n\
               proc b {} {\n    set z [expr {1 + 2}]\n    return $z\n}\n";
    let shifted = format!("# a comment line that shifts everything below it\n{src}");
    let base = CompilationUnit::build_for(src, reg.facts(), false);
    let moved = CompilationUnit::build_for(&shifted, reg.facts(), false);
    for qname in ["::a", "::b"] {
        let procedure = &base
            .ir_module
            .procedures
            .get(&fixture_id(&base.ir_module.procedures, qname))
            .expect("authored fixture body");
        let mut body = procedure.body.clone();
        rebase_script(&mut body, -i64::from(procedure.span.start()));
        let mut other = moved
            .ir_module
            .procedures
            .get(&fixture_id(&moved.ir_module.procedures, qname))
            .expect("authored fixture body")
            .body
            .clone();
        rebase_script(
            &mut other,
            -i64::from(
                moved
                    .ir_module
                    .procedures
                    .get(&fixture_id(&moved.ir_module.procedures, qname))
                    .expect("authored fixture body")
                    .span
                    .start(),
            ),
        );
        assert_ne!(
            body, other,
            "independent source/cell instances stay distinct"
        );
        rebase_script(&mut body, i64::from(procedure.span.start()));
        assert_eq!(body, procedure.body, "{qname} round trip preserves proofs");
    }
}
