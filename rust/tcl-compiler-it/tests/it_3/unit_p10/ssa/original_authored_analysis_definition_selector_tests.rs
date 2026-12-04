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
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
use tcl_compiler::ssa_source_view::*;
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
use tcl_registry::CommandRegistry; // p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use

fn unit(
    source: &str,
    registry: &CommandRegistry,
) -> tcl_compiler::compilation_unit::CompilationUnit {
    tcl_compiler::compilation_unit::CompilationUnit::build_for_with_config(
        source,
        registry.facts(),
        false,
        tcl_lexer::LexerConfig::default(),
    )
}

#[test]
fn authored_source_definitions_select_exact_represented_versions() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "set value 123\nset value TEXT\n";
    let original = unit(source, &registry);
    assert!(original.ir_module.source_metadata_input.is_none());
    let definitions = source
        .match_indices("set value")
        .map(|(offset, _)| {
            let span = tcl_lexer::Span::new(
                u32::try_from(offset).expect("fixture source offset fits u32") + 4,
                u32::try_from(offset).expect("fixture source offset fits u32") + 9,
            );
            original_analysis_definition_at_unit(&original, span, registry.facts())
                .expect("authentic represented Authored source definition")
        })
        .collect::<Vec<_>>();
    assert_eq!(definitions.len(), 2);
    assert!(definitions.iter().all(|definition| std::ptr::eq(
        definition.function(),
        std::ptr::from_ref(&original.top_level)
    )));
    assert_eq!(definitions[0].symbol(), definitions[1].symbol());
    assert_ne!(definitions[0].version(), definitions[1].version());
    let span = definitions[1].span();
    assert!(
        original_analysis_definition_at_unit(
            &original,
            tcl_lexer::Span::new(span.start() + 1, span.end()),
            registry.facts(),
        )
        .is_none()
    );
    let mut malformed = original.clone();
    malformed.top_level.source_config.strict_quoting =
        !malformed.top_level.source_config.strict_quoting;
    assert!(original_analysis_definition_at_unit(&malformed, span, registry.facts()).is_none());
}
