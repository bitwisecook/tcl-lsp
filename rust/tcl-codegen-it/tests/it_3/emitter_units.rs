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

use crate::body_identity::fixture_id;

#[test]
fn procedure_emission_keeps_body_geometry_separate_from_its_display_name() {
    crate::install_surfaces();
    use std::sync::Arc;
    use tcl_compiler::ir::{Script, Statement};
    use tcl_core_types::ByteNamespacePath;
    use tcl_names::command::{AllocationIncarnation, CommandAllocationSite};
    use tcl_names::namespace::SourceNamespaceKey;
    use tcl_names::origin::SourceOriginId;

    // Only a release's registry defines `proc`; the bare catalogue lowers
    // `proc p {} {...}` to a call and issues no body.
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let mut paths = Vec::new();
    for path in [
        ByteNamespacePath::from_segments(["a:", "b"]),
        ByteNamespacePath::from_segments(["a", ":b"]),
    ] {
        // A geometry-only artifact transport control supplies no native
        // token, original dispatch or compiler-admission receipt.
        let source = "proc p {} {return}";
        let mut ir = tcl_compiler::lowering::lower_to_ir(source, &registry);
        let mut procedure = {
            let id = fixture_id(&ir.procedures, "::p");
            ir.procedures.remove(&id)
        }
        .unwrap();
        procedure.qualified_name = "::a:::b::p".to_owned();
        procedure.body = Script::new();
        procedure.body.namespace_context = Some(Box::new(SourceNamespaceKey::Allocated {
            site: CommandAllocationSite {
                source: Arc::new(SourceOriginId::authored(&Arc::from(source))),
                offset: 0,
            },
            incarnation: AllocationIncarnation::First,
            path: path.clone(),
        }));
        procedure.body.statements.push(Statement::Return {
            span: tcl_lexer::Span::new(11, 17),
            tokens: None,
            value: None,
            value_word: None,
            expr: None,
            expr_base: None,
            command_binding: None,
            braced: true,
        });
        let procedure_id = ir.retain_procedure(procedure);
        let cfg = tcl_compiler::cfg_builder::build_cfg_codegen_with_registry(&ir, false, &registry);
        let module = tcl_codegen::codegen::emitter::codegen_module(&cfg, &ir, &registry)
            .expect("original source namespace");
        let context = module.procedure_provenance[&procedure_id]
            .namespace_context
            .as_ref()
            .unwrap();
        assert_eq!(context.path(), &path);
        assert!(matches!(
            context,
            tcl_runtime_api::CompiledNamespaceContext::ConstructedPath(_)
        ));
        let instructions = &module
            .procedures
            .get(&fixture_id(&module.procedures, "::a:::b::p"))
            .expect("authored fixture body")
            .instructions;
        let source_instructions: Vec<_> = instructions
            .iter()
            .filter(|instruction| !instruction.source_cmd_text.is_empty())
            .collect();
        assert_ne!(source_instructions, [] as [&tcl_bytecode::Instruction; 0]);
        assert!(source_instructions.iter().all(|instruction| {
            instruction.source_cmd_text.bytes() == b"return"
                && instruction.source_command_namespace == path
        }));
        paths.push(context.path().clone());
    }
    assert_ne!(paths[0], paths[1]);
}
#[test]
fn unavailable_procedure_namespace_keeps_the_original_declaration_call() {
    crate::install_surfaces();
    // Only a release's registry defines `proc`; the bare catalogue lowers
    // `proc p {} {...}` to a call and issues no body.
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let source = "proc p {} {return VALUE}";
    let mut ir = tcl_compiler::lowering::lower_to_ir(source, &registry);
    let id = fixture_id(&ir.procedures, "::p");
    let tokens = ir
        .top_level
        .statements
        .iter()
        .find_map(|statement| match statement {
            tcl_compiler::ir::Statement::Call { tokens, .. } => tokens.as_ref(),
            _ => None,
        })
        .expect("actual original declaration call");
    assert_eq!(tokens.words().len(), 4);
    let written: Vec<_> = tokens
        .words()
        .iter()
        .map(|word| {
            let span = word.original_written_span(ir.source.bytes()).unwrap();
            ir.source.bytes()[span.as_range()].to_vec()
        })
        .collect();
    assert_eq!(
        written,
        [
            b"proc".to_vec(),
            b"p".to_vec(),
            b"{}".to_vec(),
            b"{return VALUE}".to_vec()
        ]
    );
    ir.procedures.get_mut(&id).unwrap().body.namespace_context = None;
    let cfg = tcl_compiler::cfg_builder::build_cfg_codegen_with_registry(&ir, false, &registry);
    let asm = tcl_codegen::codegen::emitter::codegen_module(&cfg, &ir, &registry)
        .expect("original source namespace");
    assert!(!asm.procedures.contains_key(&id));
    assert!(!asm.procedure_provenance.contains_key(&id));
    assert!(
        asm.top_level
            .instructions
            .iter()
            .any(|instruction| instruction.source_cmd_text.bytes() == source.as_bytes())
    );
}
