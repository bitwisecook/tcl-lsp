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

//! Moved from `tcl-compiler/src/command_binding/linked_definition.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceInvocationBinding;

fn final_invocation(source: &str) -> SourceInvocationBinding {
    let registry = tcl_registry::CommandRegistry::build_default();
    let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse(
        source,
        tcl_lexer::LexerConfig::default(),
        registry.facts(),
    );
    let offset = u32::try_from(source.rfind("bridge VALUE").unwrap()).unwrap();
    bindings.invocation_at_source("", offset)
}

#[test]
fn frozen_alias_prefix_links_to_the_actual_source_procedure() {
    crate::install_surfaces();
    let source = "proc target {fixed value} {return RESULT}; interp alias {} bridge {} target FIXED; bridge VALUE";
    let binding = final_invocation(source);
    let reference = binding.command_reference("bridge").unwrap();
    assert!(reference.definition().is_none());
    let definition = binding.linked_definition("bridge").unwrap();
    assert_eq!(
        definition.kind(),
        tcl_compiler::command_binding::SourceCommandDefinitionKind::Procedure
    );
    assert_eq!(definition.allocation().site.offset, 0);
    assert!(binding.linked_definition("target").is_none());
}

#[test]
fn missing_or_observed_alias_targets_cannot_borrow_a_linked_definition() {
    crate::install_surfaces();
    for source in [
        "proc unknown args {return CUSTOM}; interp alias {} bridge {} missing; bridge VALUE",
        "proc target args {return OLD}; proc mutate args {rename target {}}; interp alias {} bridge {} target; trace add execution target enter mutate; bridge VALUE",
        "proc target args {return OLD}; proc mutate args {rename target {}}; interp alias {} bridge {} target; trace add execution bridge enter mutate; bridge VALUE",
        "proc target args {return OLD}; interp alias {} bridge {} target; rename target {}; bridge VALUE",
    ] {
        assert!(
            final_invocation(source)
                .linked_definition("bridge")
                .is_none(),
            "{source}"
        );
    }
}
