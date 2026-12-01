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

#[allow(unused_imports)]
use tcl_codegen::codegen::{CodegenCtx, Op, Operand};
#[allow(unused_imports)]
use tcl_lexer::{LexerConfig, SourceImage, Span};
#[allow(unused_imports)]
use tcl_registry::CommandRegistry;

#[test]
fn original_c91_uplevel_emits_native_frame_operation_and_defers_body_compilation() {
    crate::install_surfaces();
    for (source, concatenated) in [
        ("uplevel 1 {set x OUTER}", false),
        ("uplevel {set x OUTER}", false),
        ("uplevel 1 set x OUTER", true),
    ] {
        let context =
            crate::compiled::entry_procedure("tcl9.1", &[], source.as_bytes()).top_level_body;
        assert!(
            context
                .instructions
                .iter()
                .any(|instruction| instruction.op == Op::UPLEVEL)
        );
        assert_eq!(
            context
                .instructions
                .iter()
                .any(|instruction| instruction.op == Op::CONCAT_STK),
            concatenated
        );
        assert!(
            context
                .instructions
                .iter()
                .any(|instruction| instruction.native_compiler_selection.is_some())
        );
        assert!(
            context.lvt.native_slot_names().is_empty(),
            "script body is compiled only after frame selection"
        );
    }
}

#[test]
fn original_variable_read_uses_selected_plan_and_withdraws_missing_compiler_receipts() {
    crate::install_surfaces();
    // `set x` of a local reads its compiled slot through the selected
    // compiler and allocates no command or name literal.
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let context =
            crate::compiled::entry_procedure(name, &["x", "name"], b"set x").top_level_body;
        assert!(
            context
                .instructions
                .iter()
                .any(|instruction| matches!(instruction.op, Op::LOAD_SCALAR1 | Op::LOAD_SCALAR4)),
            "{name}"
        );
        assert!(
            context
                .instructions
                .iter()
                .any(|instruction| instruction.native_compiler_selection.is_some()),
            "{name}"
        );
        assert!(
            context.literals.is_empty(),
            "{name}: original local read allocates no command/name literal"
        );
    }
}

#[test]
fn original_dynamic_variable_target_keeps_stack_lookup_and_original_local_operand() {
    crate::install_surfaces();
    // `set $name` looks the variable up by its value on the stack; the only
    // compiled local is the parameter.
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let context =
            crate::compiled::entry_procedure(name, &["name"], b"set $name").top_level_body;
        assert!(
            context
                .instructions
                .iter()
                .any(|instruction| instruction.op == Op::LOAD_STK),
            "{name}"
        );
        assert_eq!(
            context.lvt.native_slot_names(),
            vec![Some(tcl_core_types::NameBytes::from(b"name".as_slice()))]
        );
        assert!(context.literals.is_empty(), "{name}");
    }
}
