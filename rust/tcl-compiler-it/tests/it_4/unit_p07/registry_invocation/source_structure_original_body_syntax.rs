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

//! Moved from `tcl-compiler/src/registry_invocation/source_structure/original_body_syntax.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
// p07-parent-use
use std::sync::Arc;
use tcl_compiler::analyser::types::AnalysisResult; // p07-parent-use // p07-parent-use
// p07-parent-use
use tcl_compiler::analyser::ResolvedAnalysisInput;
use tcl_compiler::registry_invocation::source_structure::*;

fn minifier_analysis(source: &str) -> AnalysisResult {
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let generation = tcl_registry::model::static_context_for_profile(profile);
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let context = Arc::new(generation.with_command_store(registry.snapshot().shared_registry()));
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    );
    let analysis = tcl_compiler::analyser::Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name);
    assert!(!analysis.allows_lexical_declaration_advice());
    analysis
}

fn original_segment(
    source: &str,
    config: tcl_lexer::LexerConfig,
    offset: usize,
) -> tcl_source::segment::SegmentedCommand {
    tcl_source::segment::segment_commands_with_offset_and_config(
        &source[offset..],
        u32::try_from(offset).unwrap(),
        config,
    )
    .remove(0)
}

#[test]
fn source_compiler_syntax_refuses_changed_handlers_and_observers() {
    crate::install_surfaces();
    for source in [
        "proc f {x} {if {$x <= 1} {return 1}}; rename if saved; proc if args {return changed}",
        "proc f {x} {if {$x <= 1} {return 1}}; trace add execution if enter callback",
        "proc f {x} {if {$x <= 1} {return 1}}; unknown_future_entry",
    ] {
        let analysis = minifier_analysis(source);
        let input = analysis.resolved_input.as_ref().unwrap();
        let inventory = OriginalBodySyntaxInventory::capture(source, &analysis).unwrap();
        let segment = original_segment(source, input.lexer_config(), source.find("if {").unwrap());
        assert!(
            inventory
                .source_expression_gaps(source, &analysis, &segment, 0, "$x<=1")
                .is_none(),
            "{source}"
        );
        assert!(
            inventory
                .script_bodies(source, &analysis, &segment)
                .is_none(),
            "{source}"
        );
    }
}
