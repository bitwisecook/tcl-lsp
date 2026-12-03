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

use super::*;
use tcl_lexer::LineIndex;
use tcl_lsp_core::semantic_tokens::{
    SemanticTokens, full_with_cu_and_analysis, legend_token_modifiers,
};
fn token_kind(name: &str) -> u32 {
    u32::try_from(
        legend_token_types()
            .iter()
            .position(|item| *item == name)
            .unwrap(),
    )
    .unwrap()
}
fn declaration_modifier() -> u32 {
    1 << legend_token_modifiers()
        .iter()
        .position(|item| *item == "declaration")
        .unwrap()
}
fn decode_semantic(st: &SemanticTokens) -> Vec<(u32, u32, u32, u32, u32)> {
    let mut line = 0u32;
    let mut col = 0u32;
    let mut out = Vec::new();
    for c in st.data.chunks(5) {
        let (dl, dc, len, kind, mods) = (c[0], c[1], c[2], c[3], c[4]);
        if dl > 0 {
            line += dl;
            col = dc;
        } else {
            col += dc;
        }
        out.push((line, col, len, kind, mods));
    }
    out
}
use tcl_compiler::analyser::Analyser;

#[test]
fn original_procedure_colours_map_formal_roles_to_their_actual_expansion_children() {
    super::super::install_surfaces();
    // naming.source.original-procedure-argument-topology
    // docs/design/analysis/name-resolution-proofs/original-procedure-argument-topology.md
    for source in [
        "proc target {fixed variable rest} {upvar 1 $variable local; set local 1}; target {*}{FIXED destination} ordinary",
        "proc target {fixed variable rest} {upvar 1 $variable local; set local 1}; interp alias {} alias {} target FIXED; alias {*}{destination} ordinary",
    ] {
        let mut analysis = Analyser::new().analyse(source, "tcl8.6");
        analysis.all_procs.clear();
        analysis.global_scope.procs.clear();
        analysis.command_invocations.clear();
        let tokens = decode_semantic(&full_with_cu_and_analysis(
            source,
            analysis.resolved_profile().unwrap(),
            analysis.resolved_registry().unwrap(),
            None,
            Some(&analysis),
        ));
        let index = LineIndex::new(source);
        let expected = index.position_at_utf16(
            u32::try_from(source.rfind("destination").unwrap()).unwrap(),
            source,
        );
        assert!(
            tokens
                .iter()
                .any(|&(line, column, _, kind, mods)| line == expected.line
                    && column == expected.character.get()
                    && kind == token_kind("variable")
                    && mods == declaration_modifier())
        );
        let ordinary = index.position_at_utf16(
            u32::try_from(source.rfind("ordinary").unwrap()).unwrap(),
            source,
        );
        assert!(
            !tokens
                .iter()
                .any(|&(line, column, _, kind, mods)| line == ordinary.line
                    && column == ordinary.character.get()
                    && kind == token_kind("variable")
                    && mods == declaration_modifier())
        );
    }
}
