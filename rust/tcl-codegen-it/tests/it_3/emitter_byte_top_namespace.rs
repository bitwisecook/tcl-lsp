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
fn opaque_byte_target_retains_its_original_path_and_rejects_donated_geometry() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = tcl_lexer::SourceImage::native(b"puts {\xff}".as_slice());
    let namespace = tcl_core_types::ByteNamespacePath::from_segments([b"N\xff".as_slice()]);
    let build = || {
        tcl_compiler::lowering::lower_script_bytes_module_for_bytecode_with_options(
            tcl_runtime_api::ScriptCompileTargetBytes {
                source: &source,
                namespace: &namespace,
            },
            &registry,
            tcl_lexer::LexerConfig::default(),
            None,
            true,
            None,
        )
        .unwrap()
    };
    let ir = build();
    assert!(ir.retained_source_bindings.is_none());
    assert!(ir.original_byte_source_namespace.is_some());
    let cfg = tcl_compiler::cfg_builder::build_cfg_codegen_with_registry(&ir, false, &registry);
    assert_eq!(
        codegen_module(&cfg, &ir, &registry)
            .unwrap()
            .source_namespace,
        namespace
    );
    let mut changed = ir.clone();
    changed.native_namespace = Some(tcl_core_types::ByteNamespacePath::root());
    assert!(codegen_module(&cfg, &changed, &registry).is_err());
    let mut foreign = build();
    foreign.original_byte_source_namespace = ir.original_byte_source_namespace.clone();
    assert!(codegen_module(&cfg, &foreign, &registry).is_err());
}
