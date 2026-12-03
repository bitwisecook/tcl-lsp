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

use bpf_tcl_ir::ir::{Inst, ProgType};
use bpf_tcl_ir::{BpfDiag, compile_module, lower_function};
use tcl_compiler::command_binding::cfg::{Function, Terminator};
use tcl_compiler::command_binding::ir::Statement;

/// End-to-end companion to the direct `map_*` checks above: an
/// unsupported operator reaching `lower_expr` through a real compile
/// (not just a direct function call) surfaces as `BpfDiag::OutOfSubset`
/// — never a panic, and never some other diagnostic code that would
/// suggest the rejection path itself is broken.
#[test]
fn out_of_subset_binop_in_a_real_program_is_rejected_not_panicked() {
    crate::install_surfaces();
    let src = "when SOCKET_FILTER {\n  setbuf pkt ctx\n  pktlen len pkt\n  if {$len eq 36} { accept }\n  drop\n}\n";
    let err = compile_module(src).unwrap_err();
    assert_eq!(err.code, BpfDiag::OutOfSubset);
}

#[test]
fn expression_variable_references_do_not_borrow_an_array_roots_scalar_slot() {
    crate::install_surfaces();
    for reference in ["$a", "${a}"] {
        let source =
            format!("when SOCKET_FILTER {{setint a 1; setint result {{{reference}}}; accept}}");
        compile_module(&source).expect("an actual scalar read stays supported");
    }
    for reference in ["$a(k)", "${a(k)}", "${a($key)}"] {
        let source =
            format!("when SOCKET_FILTER {{setint a 1; setint result {{{reference}}}; accept}}");
        let error = compile_module(&source)
            .expect_err("an array read cannot borrow the existing scalar root slot");
        assert_eq!(error.code, BpfDiag::OutOfSubset, "{reference}: {error:?}");
    }
}

#[test]
fn expression_braced_scalar_names_preserve_literal_dollar_and_namespace_bytes() {
    crate::install_surfaces();
    for name in ["$b", "ns::b", ""] {
        let source = format!(
            "when SOCKET_FILTER {{setint b 2; setint {{{name}}} 1; setint result {{${{{name}}}}}; accept}}"
        );
        compile_module(&source).expect("complete braced names resolve their own scalar slots");
        let missing =
            format!("when SOCKET_FILTER {{setint b 2; setint result {{${{{name}}}}}; accept}}");
        let error = compile_module(&missing)
            .expect_err("a complete braced name cannot fall back to another scalar slot");
        assert_eq!(error.code, BpfDiag::UndefinedVar, "{name}: {error:?}");
    }
}

#[test]
fn canonical_report_label_cannot_emit_a_different_bpf_operation() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("bpf").commands();
    let mut function = Function::new("::handler", "entry");
    function
        .blocks
        .get_mut(&function.entry)
        .unwrap()
        .statements
        .push(Statement::Call {
            span: tcl_lexer::Span::new(4, 11),
            command: "not_bpf".into(),
            canonical_command: Some("drop".into()),
            args: vec![],
            defs: vec![],
            reads: vec![],
            reads_own_defs: false,
            safe_on_uninit: false,
            foreach_groups: None,
            tokens: None,
        });
    let error = lower_function(&function, ProgType::SocketFilter, registry)
        .expect_err("a report label cannot replace the actual closed DSL head");
    assert_eq!(error.code, BpfDiag::UnknownCommand);
    assert!(error.msg.contains("not_bpf"));
}

#[test]
fn coroutine_barrier_uses_registry_identity_for_specific_diagnostic() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("bpf").commands();
    let mut func = Function::new("::handler", "entry");
    let entry = func.entry;
    func.blocks
        .get_mut(&entry)
        .expect("entry block")
        .statements
        .push(Statement::Barrier {
            span: tcl_lexer::Span::new(4, 11),
            reason: "opaque callback".into(),
            command: "local_yield".into(),
            canonical_command: Some("yield".into()),
            args: vec!["value".into()],
            tokens: None,
        });

    let err = lower_function(&func, ProgType::SocketFilter, registry)
        .expect_err("a coroutine barrier cannot lower to one bounded BPF run");
    assert_eq!(err.code, BpfDiag::OutOfSubset);
    assert_eq!(err.span, tcl_lexer::Span::new(4, 11));
    assert!(err.msg.contains("`yield`: concurrency is not supported"));
}

#[test]
fn observed_native_completion_is_not_synthesised_as_a_bpf_verdict() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("bpf").commands();
    let mut func = Function::new("::handler", "entry");
    let span = tcl_lexer::Span::new(7, 18);
    func.blocks.get_mut(&func.entry).unwrap().terminator = Some(Terminator::Complete {
        route: tcl_registry::completion_route::InvocationCompletionRoute::ProcessExit,
        span: Some(span),
    });
    let err = lower_function(&func, ProgType::SocketFilter, registry).unwrap_err();
    assert_eq!(err.code, BpfDiag::OutOfSubset);
    assert_eq!(err.span, span);
    assert!(err.msg.contains("runtime completion handling"));
}

/// Integer literals in the DSL come from the toolchain's one number
/// facility, so the eBPF backend reads a numeral exactly as the bytecode
/// backend and the VM would under the same dialect.
///
/// The `bpf` profile is a 9.x dialect, so all four radix prefixes exist, `_`
/// is a digit separator, and a bare leading zero is decimal.
#[test]
fn integer_literals_follow_the_target_dialects_number_grammar() {
    crate::install_surfaces();
    for (text, want) in [
        ("42", Some(42)),
        ("+42", Some(42)),
        ("0x1f", Some(31)),
        ("0b1011", Some(11)),
        ("0o17", Some(15)),
        ("0d99", Some(99)),
        ("1_000", Some(1000)),
        ("010", Some(10)),
        ("0o8", None),
        ("0x", None),
        ("3.5", None),
        ("nope", None),
        ("99999999999999999999999", None),
    ] {
        let source = format!("when SOCKET_FILTER {{\n  setint probe {{{text}}}\n  accept\n}}\n");
        let read = compile_module(&source).ok().and_then(|module| {
            module.programs[0]
                .program
                .blocks
                .iter()
                .flat_map(|block| &block.insts)
                .find_map(|inst| match inst {
                    Inst::Const { val, .. } => Some(*val),
                    _ => None,
                })
        });
        assert_eq!(read, want, "numeral {text:?}");
    }
}
