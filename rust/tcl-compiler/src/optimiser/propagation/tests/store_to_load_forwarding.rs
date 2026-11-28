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

//! O127: a computed single-use assignment forwarded into its use, and what between them stops it.

use super::*;

/// Run the whole optimiser (raw, unfiltered) so the registry is
/// threaded — needed for the O127 store-to-load-forwarding pass,
/// which bails without a registry.
fn o127(source: &str) -> Vec<Optimisation> {
    crate::optimiser::optimise_raw_for_profile(
        source,
        &registry(),
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
    )
    .into_iter()
    .filter(|o| o.code == DiagCode::O127)
    .collect()
}

#[test]
fn o127_operand_selection_follows_the_actual_alias_cell() {
    use crate::ssa::SsaSourceView;
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for names in [("value", "pointer"), ("pointer", "value")] {
        let source = format!(
            "proc p {{input}} {{set {} [llength $input]; set other [llength $input]; upvar 0 {} {}; puts ${{{}}}}}",
            names.0, names.0, names.1, names.1
        );
        let unit = CompilationUnit::build_for(&source, registry, false);
        let function = unit.function("::p").unwrap();
        let mut checked = false;
        for (&block, body) in &function.ssa.blocks {
            for (index, statement) in body.statements.iter().enumerate() {
                let Some(tokens) = statement.statement.tokens() else {
                    continue;
                };
                if tokens.argv_texts.first().map(String::as_str) != Some("puts") {
                    continue;
                }
                let view = SsaSourceView::at_statement(&function.ssa, block, index);
                let operand = &tokens.words()[1];
                let read = view.read_word(operand).unwrap();
                let version = read.version.unwrap();
                let (span, prior_effect) = locate_use_var(
                    tokens,
                    view,
                    read.symbol,
                    version,
                    registry,
                    unit.ir_module.lexer_config,
                )
                .unwrap();
                assert!(!prior_effect);
                let span = tcl_lexer::word_span_at(&source, span);
                assert_eq!(
                    &source[span.start() as usize..span.end() as usize],
                    format!("${{{}}}", names.1)
                );
                let other = view.reaching_binding("other", registry).unwrap().symbol;
                assert_ne!(other, read.symbol);
                assert!(
                    locate_use_var(
                        tokens,
                        view,
                        other,
                        version,
                        registry,
                        unit.ir_module.lexer_config
                    )
                    .is_none()
                );
                checked = true;
            }
        }
        assert!(checked);
        assert!(
            o127(&source).is_empty(),
            "an aliased receiver cannot move its store"
        );
    }
}
