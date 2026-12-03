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

//! Original procedure argument roles and argv: native and Logical owners and their refusals.

use super::*;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;

#[test]
fn original_logical_procedure_roles_keep_declaration_layout_separate_from_allocation_advice() {
    crate::install_surfaces();
    // naming.compiler.original-positioned-callee-body-availability
    // docs/design/analysis/name-resolution-proofs/original-positioned-callee-body-availability.md
    // naming.source.original-point-operand-projection
    // docs/design/analysis/name-resolution-proofs/original-point-operand-projection.md
    let context = logical_script_context();
    for source in [
        "proc selected {value} {}; selected VALUE",
        "proc selected {prefix value} {}; interp alias {} forwarded {} selected PREFIX; forwarded VALUE",
        "proc selected {value} {}; return DONE; selected {[inert CHILD]}",
    ] {
        let (analysis, tokens) = logical_original_tokens(source, &context);
        let input = analysis.resolved_input.as_ref().unwrap();
        assert!(input.has_logical_source_name_context());
        let binding = tokens.source_binding().unwrap();
        assert!(binding.proved_execution_target().is_none());
        assert!(binding.proved_handler_target().is_none());
        let mut changed = tokens.clone();
        changed.synthetic =
            Some(tcl_compiler::command_binding::ir::SyntheticMarker::EvaluatedArguments);
        let mut altered_config = input.lexer_config();
        altered_config.strict_quoting = !altered_config.strict_quoting;
    }
}

#[test]
fn original_logical_procedure_argv_keeps_unentered_alias_prefix_and_literal_child() {
    crate::install_surfaces();
    // naming.compiler.original-positioned-callee-body-availability
    // docs/design/analysis/name-resolution-proofs/original-positioned-callee-body-availability.md
    // Lexical argv roles retain the real declaration prefix, not a call frame.
    let context = logical_script_context();
    let source = "proc café {prefix value} {}; interp alias {} forwarded {} café PREFIX; return DONE; forwarded {[inert CHILD]}";
    let (_analysis, tokens) = logical_original_tokens(source, &context);
    let binding = tokens.source_binding().unwrap();
    assert!(binding.unknown);
    assert_eq!(
        binding.targets,
        [] as [tcl_compiler::command_binding::SourceCommandTarget; 0]
    );
    assert!(binding.proved_execution_target().is_none());
    assert!(binding.proved_handler_target().is_none());
    assert_ne!(
        binding.runtime_reachability(),
        tcl_compiler::command_binding::SourceRuntimeReachability::Reached
    );
    assert_ne!(
        binding.runtime_reachability(),
        tcl_compiler::command_binding::SourceRuntimeReachability::Conditional
    );
}

#[test]
fn original_logical_procedure_argv_cannot_repair_open_or_registry_targets() {
    crate::install_surfaces();
    // naming.compiler.original-positioned-callee-body-availability
    // docs/design/analysis/name-resolution-proofs/original-positioned-callee-body-availability.md
    let context = logical_script_context();
    for source in [
        "proc selected {value} {}; unknown; selected VALUE",
        "proc selected {prefix value} {}; interp alias {} forwarded {} selected [unknown]; forwarded VALUE",
        "proc selected {value} {}; return DONE; list VALUE",
    ] {
        let (_analysis, tokens) = logical_original_tokens(source, &context);
        let binding = tokens.source_binding().unwrap();
        assert!(binding.proved_execution_target().is_none());
        assert!(binding.proved_handler_target().is_none());
    }
}
