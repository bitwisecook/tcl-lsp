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

//! Moved from `tcl-compiler/src/command_binding/conditional_body.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;

#[test]
fn declared_caller_navigation_keeps_definition_without_an_actual_dispatch() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let config = tcl_lexer::LexerConfig::from_grammar(registry.profile().unwrap().grammar);
    let source = "proc setter {target} {upvar 1 $target local; set local VALUE}\noo::class create C {constructor {} {setter name; puts $name}; method other {} {puts $elsewhere}}";
    let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse(
        source,
        config,
        registry.facts(),
    );
    let offset = u32::try_from(source.find("setter name").unwrap()).unwrap();
    let segment =
        tcl_source::segment::segment_commands_with_offset_and_config("setter name", offset, config)
            .remove(0);
    let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        config,
        &segment,
    );
    bindings.stamp_original_tokens(&mut tokens);
    assert!(
        tokens
            .source_binding()
            .unwrap()
            .proved_execution_target()
            .is_none()
    );
}
