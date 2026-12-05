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

use tcl_binding::registry_invocation::source_structure::source_registry_words;

fn child(
    source: &str,
    spelling: &str,
    config: tcl_lexer::LexerConfig,
) -> tcl_source::segment::SegmentedCommand {
    let start = source.rfind(spelling).unwrap();
    tcl_source::segment::segment_commands_with_offset_and_config(
        &source[start..start + spelling.len()],
        u32::try_from(start).unwrap(),
        config.nested(),
    )
    .remove(0)
}

#[test]
fn original_expression_catalogue_keeps_aliases_and_rejects_inert_or_replaced_commands() {
    crate::install_surfaces();
    for source in [
        "expr {{[set inert $unread]} eq \"${active}\" && [set value $nested]}",
        "interp alias {} expression {} expr; expression {[set value $nested]}",
    ] {
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
        let config = analysis.body_lexer_config.unwrap();
        let selected = child(source, "set value $nested", config);
        assert!(source_registry_words(source, &analysis, &selected).is_some());
        if source.contains("set inert") {
            let inert = child(source, "set inert $unread", config);
            assert!(source_registry_words(source, &analysis, &inert).is_none());
        }
        let foreign = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl9.0");
        let mut changed = analysis.clone();
        changed.resolved_input = foreign.resolved_input;
        assert!(source_registry_words(source, &changed, &selected).is_none());
    }
    for source in [
        "proc expr {args} {}; expr {[set value $nested]}",
        "proc set {args} {}; expr {[set value $nested]}",
    ] {
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
        let selected = child(
            source,
            "set value $nested",
            analysis.body_lexer_config.unwrap(),
        );
        assert!(source_registry_words(source, &analysis, &selected).is_none());
    }
}
