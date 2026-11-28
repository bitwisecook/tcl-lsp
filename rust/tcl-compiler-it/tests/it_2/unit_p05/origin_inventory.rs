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

//! Moved from `tcl-compiler/src/command_binding/origin_inventory.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_compiler::command_binding::SourceCommandBindings;

use tcl_names::command::CommandAllocationSite;

#[test]
fn unknown_selected_namespace_preserves_only_absolute_command_lookup() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let frame = tcl_names::variable::VariableExecutionFrame::Selected {
        selector: tcl_registry::FrameLevel::Relative(1),
        namespace: None,
    };
    for (source, absolute) in [("::set ::fixed 1", true), ("set ::fixed 1", false)] {
        let analysis =
            SourceCommandBindings::analyse(source, tcl_lexer::LexerConfig::default(), &registry);
        let selected = analysis
            .analyse_script_at_site(
                source,
                0,
                0,
                &frame,
                tcl_lexer::LexerConfig::default(),
                &registry,
            )
            .unwrap();
        let binding = selected.invocation_at_source("", 0);
        assert!(!binding.variable_context.namespace_known);
        assert_eq!(binding.proved_execution_target().is_some(), absolute);
    }
}

#[test]
fn catch_output_cells_are_written_after_the_body_completes() {
    crate::install_surfaces();
    let source = "set r OLD; catch {unset r} r; list [info exists r]";
    let analysis = SourceCommandBindings::analyse(
        source,
        tcl_lexer::LexerConfig::default(),
        &tcl_registry::CommandRegistry::build_default(),
    );
    let offset = u32::try_from(source.rfind("list").unwrap()).unwrap();
    let binding = analysis.invocation_at_source("list", offset);
    assert_eq!(
        binding.evaluated_argument_values,
        vec![Some("1".to_owned())].into()
    );
}

#[test]
fn frozen_eval_script_keeps_its_own_selected_command() {
    crate::install_surfaces();
    let source = "set script {list retained}; eval $script";
    let config = tcl_lexer::LexerConfig::default();
    let registry = tcl_registry::CommandRegistry::build_default();
    let analysis = SourceCommandBindings::analyse(source, config, &registry);
    let parent = CommandAllocationSite {
        source: Arc::clone(analysis.source_origin().unwrap()),
        offset: u32::try_from(source.find("eval").unwrap()).unwrap(),
    };
    let script = analysis.executed_script_at(&parent, 0).unwrap();
    assert_eq!(script.text.bytes(), b"list retained");
    assert_ne!(script.origin, parent.source);
    assert!(
        analysis
            .invocation_at_origin(&script.origin, script.base())
            .proved_execution_target()
            .is_some_and(|target| target.command == "::list")
    );
    assert!(
        analysis
            .invocation_at_source("", 0)
            .proved_execution_target()
            .is_some_and(|target| target.command == "::set")
    );
}
