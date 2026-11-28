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
use std::collections::HashMap;
#[allow(unused_imports)]
use tcl_codegen::codegen::{CodegenCtx, FunctionAsm, ModuleAsm};
#[allow(unused_imports)]
use tcl_compiler::cfg::{CfgModule, Function as CfgFunction};
#[allow(unused_imports)]
use tcl_compiler::ir::Module as IrModule;
#[allow(unused_imports)]
use tcl_registry::CommandRegistry;
#[allow(unused_imports)]
use tcl_runtime_api::SourceCompilationScope as ModuleEmissionScope;

use tcl_codegen::codegen::emitter::*;

#[test]
fn top_artifact_namespace_uses_original_entry_and_ignores_reporting_labels() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "proc helper {} {return VALUE}; helper";
    let ir = tcl_compiler::lowering::lower_to_ir_for_bytecode(source, &registry);
    let cfg = tcl_compiler::cfg_builder::build_cfg_codegen_with_registry(&ir, false, &registry);
    let original = codegen_module(&cfg, &ir, &registry).unwrap();
    let mut reported = ir.clone();
    reported.top_level_namespace = "::unrelated::report".to_owned();
    let changed = codegen_module(&cfg, &reported, &registry).unwrap();
    assert_eq!(original.source_namespace, changed.source_namespace);
    assert!(original.source_namespace.is_root());
    assert_eq!(original.source.bytes(), source.as_bytes());
}

#[test]
fn explicit_script_target_keeps_its_typed_source_namespace() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "puts VALUE";
    let ir = tcl_compiler::lowering::lower_script_module_for_bytecode(
        source,
        "actual::scope",
        &registry,
        tcl_lexer::LexerConfig::default(),
        None,
        true,
    );
    let cfg = tcl_compiler::cfg_builder::build_cfg_codegen_with_registry(&ir, false, &registry);
    let asm = codegen_module(&cfg, &ir, &registry).unwrap();
    let expected = tcl_core_types::ByteNamespacePath::from_segments(["actual", "scope"]);
    assert_eq!(asm.source_namespace, expected);
    assert_eq!(asm.source.bytes(), source.as_bytes());
}

#[test]
fn missing_top_namespace_refuses_the_artifact_and_preserves_original_source() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "proc helper {} {return VALUE}; helper";
    let original = tcl_compiler::lowering::lower_to_ir_for_bytecode(source, &registry);
    let cfg =
        tcl_compiler::cfg_builder::build_cfg_codegen_with_registry(&original, false, &registry);
    for mode in 0..3 {
        let mut changed = original.clone();
        match mode {
            0 => changed.top_level_namespace_context = None,
            1 => changed.retained_source_bindings = None,
            _ => {
                changed.top_level_namespace_context = Some(
                    tcl_names::namespace::SourceNamespaceKey::authored("::donated"),
                );
            }
        }
        assert!(matches!(
            codegen_module(&cfg, &changed, &registry),
            Err(tcl_runtime_api::CompileError::Unsupported(_))
        ));
        assert_eq!(changed.own_source().bytes(), source.as_bytes());
        assert_eq!(changed.top_level.statements, original.top_level.statements);
    }
}
