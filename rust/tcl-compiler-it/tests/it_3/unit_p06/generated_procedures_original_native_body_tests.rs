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

#[test]
fn original_native_source_cards_require_complete_original_header_grammar() {
    crate::install_surfaces();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let config =
        tcl_lexer::LexerConfig::for_file_grammar(context.commands().profile().unwrap().grammar);
    let missing = tcl_compiler::lowering::lower_to_ir_with(
        tcl_compiler::lowering::Lowerer::with_config(context.commands().facts(), config),
        "proc f {} {return VALUE}",
    );
    assert!(
        missing
            .facts
            .original_native_declaration_body_units
            .is_empty()
    );
}
