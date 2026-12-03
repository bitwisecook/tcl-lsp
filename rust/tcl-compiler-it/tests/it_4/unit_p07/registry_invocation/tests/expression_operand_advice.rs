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

//! Original expression contexts and operand advice: sites, availability and refusals.

use super::*;

#[test]
fn default_return_operand_advice_preserves_generic_calls_and_replacements() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for (source, expected) in [
        ("proc make {} {return [list VALUE]}", vec!["[list VALUE]"]),
        ("proc make {} {return -code error VALUE}", vec![]),
        (
            "rename return stock_return; proc return args {list PLAIN}; proc make {} {return [list VALUE]}",
            vec![],
        ),
    ] {
        let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_profile(
            source,
            registry.facts(),
            false,
            registry.profile().unwrap(),
        );
        let procedure = unit
            .ir_module
            .procedures
            .get(&fixture_id(&unit.ir_module.procedures, "::make"))
            .expect("authored fixture body");
        let mut values = Vec::new();
        tcl_compiler::command_binding::ir::for_each_statement(&procedure.body, &mut |statement| {
            if let Some(tokens) = procedure
                .body
                .retained_source_tokens_for_statement(statement)
            {
                values.extend(
                    advisory_return_values(registry.facts(), tokens)
                        .into_iter()
                        .map(|word| word.legacy_text()),
                );
            }
        });
        assert_eq!(values, expected, "{source}");
    }
}
