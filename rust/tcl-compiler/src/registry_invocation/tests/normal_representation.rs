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

//! Normal representation and taint: handler proofs, value contracts and pattern layouts.

use super::*;

#[test]
fn normal_pattern_layout_uses_closed_original_read_values() {
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    for (source, expected) in [
        (
            "proc p {outer inner s} {set re seed; if {$outer} {if {$inner} {set re left}}; regsub -command $re $s callback out}",
            Some(1),
        ),
        (
            "proc p {flag s} {set re seed; if {$flag} {set re -command}; regsub $re $s callback out}",
            None,
        ),
        ("proc p {re s} {regsub -command $re $s callback out}", None),
        (
            "proc p {flag s} {set re seed; if {$flag} {set re left}; proc observer args {}; trace add variable re read observer; regsub -command $re $s callback out}",
            None,
        ),
    ] {
        let cu = crate::compilation_unit::CompilationUnit::build_for(source, registry, false);
        let statement = cu
            .ir_module
            .procedures
            .get(&fixture_id(&cu.ir_module.procedures, "::p"))
            .expect("authored fixture body")
            .body
            .statements
            .last()
            .unwrap();
        let normal = normal_representation_invocation(registry, None, statement.tokens().unwrap());
        assert_eq!(
            normal
                .as_ref()
                .and_then(|normal| normal.pattern_source_argument_index(registry)),
            expected,
            "{source}"
        );
        if let Some(normal) = normal
            && matches!(normal.proof, NormalRepresentationProof::PatternLayout(_))
        {
            assert!(normal.argument_type_hint(1).is_none());
            assert_eq!(normal.operand_roles(), []);
            assert_eq!(
                normal.representation_effect(),
                tcl_registry::RepresentationEffect::None
            );
            assert!(normal.value_assignment().is_none());
        }
    }
}
