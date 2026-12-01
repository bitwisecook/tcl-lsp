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
use std::collections::{HashMap, HashSet};
#[allow(unused_imports)]
use tcl_codegen::codegen::{CodegenCtx, Op, Operand};
#[allow(unused_imports)]
use tcl_compiler::expr_ast::ExprNode;
#[allow(unused_imports)]
use tcl_lexer::{LexerConfig, Span};
#[allow(unused_imports)]
use tcl_registry::CommandRegistry;

/// The iRules shape: a C9 core running an authored C8.4 naming simulation.
fn authored_vm() -> tcl_vm::Vm {
    let host = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
    let mut vm = tcl_vm::Vm::with_native_core(
        Box::new(std::io::sink()),
        std::rc::Rc::new(tcl_vm::host_native::NativeHost::new()),
        host,
        tcl_registry::special_vars::NativeBootstrapInputs::default(),
    )
    .expect("C9 core");
    let profile = tcl_dialect::DialectProfile::irules();
    vm.set_dialect_profile(profile);
    assert!(vm.set_command_surface_profile(host));
    vm.set_compiler(Box::new(
        tcl_codegen::compile_service::BytecodeCompileService::for_profile(profile),
    ));
    assert!(vm.set_native_engine_profile(host));
    assert!(vm.set_logical_eval_object_provider(
        tcl_native_model::native_eval_object::LogicalEvalObjectProvider::Tcl84CoreSimulation
    ));
    assert!(vm.set_logical_source_word_provider(
        tcl_native_model::LogicalSourceWordProvider::Tcl84CoreSimulation
    ));
    assert!(vm.set_logical_expression_parse_provider(
        tcl_native_model::LogicalExpressionParseProvider::Tcl84CoreSimulation,
    ));
    assert!(vm.set_logical_quote_provider(
        tcl_native_model::LogicalExpressionQuoteProvider::Tcl84CoreSimulation,
    ));
    assert!(vm.set_logical_numeric_provider(
        tcl_syntax::logical_numeric_simulation::AuthoredLogicalNumericSimulation::Tcl84Core
    ));
    assert!(
        vm.set_logical_name_provider(tcl_syntax::naming::NamePolicyProtocol::authored_tcl(
            tcl_dialect::TclVersion::V8_4
        ))
    );
    assert!(vm.set_logical_compiled_variable_provider(
        tcl_native_model::native_compiled_variables::LogicalCompiledVariableProvider::Tcl84CoreSimulation
    ));
    assert!(vm.set_logical_source_file_provider(Some(
        tcl_native_model::source_file::LogicalSourceFileProvider::Tcl84CoreSimulation,
    )));
    assert!(vm.set_logical_math_function_provider(Some(
        tcl_runtime_api::expression_policy::AuthoredMathFunctionProvider::Tcl84Core,
    )));
    vm
}

/// What `script` answers, or `None` when the VM refuses it.
fn answered(vm: &mut tcl_vm::Vm, script: &str) -> Option<String> {
    let completion = vm.eval_source(script).ok()?;
    assert_eq!(completion.code, tcl_vm::Code::Ok, "{script}");
    Some(completion.result.to_str().to_string())
}

/// C Tcl dispatches a bracket child through the command's current binding: a
/// procedure compiled before `llength` is replaced answers the replacement.
/// Bytecode compiled for the builtin must never answer `0` afterwards.
#[test]
fn an_authored_bracket_child_never_runs_a_superseded_builtin() {
    crate::install_surfaces();
    let mut vm = authored_vm();
    let child = "set y [llength [info commands ::nope]]";
    assert_eq!(answered(&mut vm, child).as_deref(), Some("0"));
    assert!(answered(&mut vm, &format!("proc p {{}} {{{child}}}")).is_some());
    assert_eq!(answered(&mut vm, "p").as_deref(), Some("0"));
    assert!(
        answered(
            &mut vm,
            "rename llength ::saved_llength; proc llength args {return rebound}"
        )
        .is_some()
    );
    for script in [child, "p"] {
        let after = answered(&mut vm, script);
        assert!(
            after.is_none() || after.as_deref() == Some("rebound"),
            "{script}: {after:?}"
        );
    }
}
