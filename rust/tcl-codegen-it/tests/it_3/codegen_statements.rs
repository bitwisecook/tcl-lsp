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

use tcl_codegen::codegen::{CodegenCtx, Op, Operand};
use tcl_compiler::command_binding::ir::Statement;

use tcl_compiler::expr_ast::ExprNode;
use tcl_lexer::Span;
use tcl_registry::CommandRegistry;

fn opcodes(ctx: &CodegenCtx) -> Vec<Op> {
    ctx.instructions.iter().map(|i| i.op).collect()
}

fn sp() -> Span {
    Span::new(0, 0)
}

fn compare_native_namespace_case(name: &str, case: usize, source: &[u8], row: &str) {
    let columns = tcl_test_support::fixture::tsv_fields(row).collect::<Vec<_>>();
    if columns[2] == "-1" {
        // The release has no argument expansion: nothing to compile.
        return;
    }
    if source.starts_with(b"variable {*}") || source.starts_with(b"global {*}") {
        // tclsh compiles a literal expansion here; the interpreter's compile
        // of such a body yields no unit, so there is nothing to compare.
        return;
    }
    let body = std::str::from_utf8(source).expect("ASCII fixture body");
    let context = std::panic::catch_unwind(|| crate::compiled::proc_body(name, "ns val", body))
        .unwrap_or_else(|_| panic!("{name}/{case}: {body:?} not compiled"));
    for (column, op) in [(2, Op::VARIABLE), (3, Op::NSUPVAR)] {
        assert_eq!(
            context.instructions.iter().filter(|i| i.op == op).count(),
            columns[column].parse::<usize>().unwrap(),
            "{name}/{case}/{op:?}"
        );
    }
    let locals = context
        .lvt
        .native_slot_names()
        .iter()
        .map(|name| {
            use std::fmt::Write;
            name.as_ref()
                .unwrap()
                .as_bytes()
                .iter()
                .fold(String::new(), |mut hex, byte| {
                    write!(hex, "{byte:02x}").unwrap();
                    hex
                })
        })
        .collect::<Vec<_>>()
        .join(",");
    assert_eq!(locals, columns[4], "{name}/{case}");
    if case == 15 && name != "tcl8.4" {
        assert!(
            context
                .literals
                .entries()
                .iter()
                .any(|literal| literal.bytes() == b"::"),
            "{name}: failed first global tail retains its implicit literal"
        );
    }
}

/// A `Statement::Call` carrying the `<empty_clause>` name.
fn empty_clause_call(marked: bool) -> Statement {
    Statement::Call {
        span: sp(),
        command: "<empty_clause>".into(),
        canonical_command: None,
        args: vec![],
        defs: vec![],
        reads: vec![],
        reads_own_defs: false,
        safe_on_uninit: false,
        tokens: marked.then(|| {
            tcl_compiler::command_binding::ir::CommandTokens::marker(
                tcl_compiler::command_binding::ir::SyntheticMarker::EmptyClause,
            )
        }),
        foreach_groups: None,
    }
}

#[test]
fn folded_script_without_original_words_requires_a_provider() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let body =
        tcl_compiler::command_binding::ir::Script::from_statements(vec![Statement::AssignConst {
            span: Span::new(0, 1),
            name: "x".to_owned(),
            name_braced: false,
            value: "CHILD".to_owned(),
            value_span: None,
        }]);
    let statement = Statement::Block {
        span: Span::new(0, 1),
        body,
        namespace: "::".to_owned(),
        tokens: None,
        error_context: Some(tcl_registry::InlineBodyErrorContext::SameFrameScriptEvaluation),
    };
    ctx.emit_stmt(&statement, &mut false);
    let function = ctx.into_function_asm("unknown-body".to_owned());
    assert_eq!(
        function.native_compilation_preflight,
        tcl_runtime_api::NativeCompilationPreflight::ProviderRequired
    );
    assert_eq!(function.instructions, [] as [tcl_bytecode::Instruction; 0]);
    assert!(
        !function
            .literals
            .entries()
            .iter()
            .any(|literal| literal.bytes() == b"CHILD")
    );
}

#[test]
fn opaque_native_statement_emits_original_literal_bytes_and_generic_dispatch() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let statement = tcl_compiler::command_binding::ir::native_call_for_test(b"opaque \xff");
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let mut generic = false;
    ctx.emit_stmt(&statement, &mut generic);
    assert!(generic);
    assert_eq!(
        opcodes(&ctx),
        [Op::NOP, Op::PUSH1, Op::PUSH1, Op::INVOKE_STK1, Op::POP]
    );
    assert_eq!(
        ctx.instructions[0].source_command_boundary,
        tcl_bytecode::SourceCommandBoundary::Start
    );
    assert_eq!(ctx.literals.entries()[0].bytes(), b"opaque");
    assert_eq!(ctx.literals.entries()[1].bytes(), b"\xff");
    assert!(
        ctx.instructions
            .iter()
            .filter(|instruction| instruction.op == Op::PUSH1)
            .all(|instruction| instruction.push_verbatim)
    );
}

#[test]
fn native_array_indices_emit_iteratively_from_the_full_original_arena() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = include_bytes!("../../../tcl-compiler/tests/data/native_deep_array_word.tcl");
    let statement = tcl_compiler::command_binding::ir::native_call_for_test(source);
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let mut generic = false;
    ctx.emit_stmt(&statement, &mut generic);
    assert!(generic);
    assert_eq!(
        ctx.instructions
            .iter()
            .filter(|instruction| instruction.op == Op::LOAD_ARRAY_STK)
            .count(),
        2000,
    );
    assert!(
        ctx.literals
            .entries()
            .iter()
            .any(|literal| literal.bytes() == b"x\xff")
    );
    assert_eq!(
        ctx.instructions
            .iter()
            .filter(|instruction| instruction.op == Op::INVOKE_STK1)
            .count(),
        1,
    );
}

#[test]
fn native_registered_return_keeps_original_result_and_exception_range_exit() {
    crate::install_surfaces();
    // `return VALUE` compiles to the release's own exit: `done` at the end
    // of a procedure body, `returnImm 0 1` under a catch or in a script,
    // with the empty private options pushed before it.
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for (procedure, catch_depth, terminal) in [
            (true, 0, Op::DONE),
            (true, 1, Op::RETURN_IMM),
            (false, 0, Op::RETURN_IMM),
        ] {
            if name == "tcl8.4" && (!procedure || catch_depth != 0) {
                continue; // Native C8.4 deliberately invokes these returns.
            }
            let context = match (procedure, catch_depth) {
                (true, 0) => crate::compiled::proc_body(name, "", "return {A tail}"),
                (true, _) => crate::compiled::proc_body(name, "", "catch {return {A tail}}"),
                _ => crate::vm_compiled::top_level(name, "return {A tail}"),
            };
            assert!(
                context
                    .instructions
                    .iter()
                    .any(|instruction| instruction.op == terminal),
                "{name}/{procedure}/{catch_depth}"
            );
            assert!(
                !context
                    .instructions
                    .iter()
                    .any(|instruction| matches!(instruction.op, Op::INVOKE_STK1 | Op::INVOKE_STK4)),
                "{name}/{procedure}/{catch_depth}"
            );
            assert!(
                context
                    .literals
                    .entries()
                    .iter()
                    .any(|literal| literal.bytes() == b"A tail")
            );
            if terminal == Op::RETURN_IMM {
                let exit = context
                    .instructions
                    .iter()
                    .position(|instruction| instruction.op == terminal)
                    .unwrap();
                assert_eq!(
                    context.instructions[exit].operands,
                    vec![Operand::Imm(0), Operand::Imm(1)]
                );
                assert!(matches!(
                    context.instructions[exit - 1].op,
                    Op::PUSH1 | Op::PUSH4
                ));
            }
        }
    }
}

#[test]
fn native_registered_return_options_keep_private_literals_and_ordered_stack_operands() {
    crate::install_surfaces();
    for name in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for source in [
            b"return -level 0 -code error -options {-custom kept -errorcode CUSTOM} BODY"
                .as_slice(),
            b"return -options $options $result",
            b"return -code $code $result",
        ] {
            let body = std::str::from_utf8(source).expect("ASCII fixture");
            let context = crate::compiled::proc_body(name, "options result code", body);
            if source.starts_with(b"return -level") {
                let instruction = context
                    .instructions
                    .iter()
                    .position(|instruction| instruction.op == Op::RETURN_IMM)
                    .unwrap();
                assert_eq!(
                    context.instructions[instruction].operands,
                    vec![Operand::Imm(1), Operand::Imm(0)]
                );
                let Operand::Imm(slot) = context.instructions[instruction - 1].operands[0] else {
                    panic!("private options PUSH")
                };
                assert!(
                    matches!(context.literals.entries()[usize::try_from(slot).unwrap()].allocation(),tcl_bytecode::NativeLiteralAllocation::PrivateReturnOptions(recipe) if (recipe.code,recipe.level,recipe.size)==(1,0,2))
                );
                assert!(
                    context.literals.entries()[usize::try_from(slot).unwrap()]
                        .byte_payload()
                        .is_none()
                );
            } else if name == "tcl8.5" && source.starts_with(b"return -code") {
                assert!(context.instructions.iter().any(|instruction| matches!(
                    instruction.op,
                    Op::INVOKE_STK1 | Op::INVOKE_STK4
                )));
            } else {
                assert!(
                    context
                        .instructions
                        .iter()
                        .any(|instruction| instruction.op == Op::RETURN_STK)
                );
                assert!(!context.instructions.iter().any(|instruction| matches!(
                    instruction.op,
                    Op::INVOKE_STK1 | Op::INVOKE_STK4
                )));
                if source.starts_with(b"return -code") {
                    assert!(
                        context
                            .instructions
                            .iter()
                            .any(|instruction| instruction.op == Op::LIST
                                && instruction.operands == vec![Operand::Imm(2)])
                    );
                }
            }
        }
    }
}

#[test]
fn native_namespace_emission_matches_all_100_instruction_and_local_windows() {
    crate::install_surfaces();
    let bodies: [&[u8]; 20] = [
        b"variable v",
        b"variable {}",
        b"variable :::",
        b"variable {a)}",
        b"variable v $val w [set x 3]",
        b"variable v 1 {a)} 2",
        b"variable ${ns}::v",
        b"variable ${ns}v",
        b"variable ${ns}::[set x 1]",
        b"variable ${ns}::v 1 ${ns}v 2",
        b"variable {*}{v 1}",
        b"variable",
        b"global v",
        b"global {}",
        b"global :::",
        b"global {a)}",
        b"global ${ns}::v",
        b"global ${ns}v",
        b"global v {a)}",
        b"global {*}{v w}",
    ];
    for (name, expected) in [
        (
            "tcl8.4",
            include_str!("../../../tcl-registry/tests/data/native_namespace_bindings/8.4.20.tsv"),
        ),
        (
            "tcl8.5",
            include_str!("../../../tcl-registry/tests/data/native_namespace_bindings/8.5.19.tsv"),
        ),
        (
            "tcl8.6",
            include_str!("../../../tcl-registry/tests/data/native_namespace_bindings/8.6.18.tsv"),
        ),
        (
            "tcl9.0",
            include_str!("../../../tcl-registry/tests/data/native_namespace_bindings/9.0.4.tsv"),
        ),
        (
            "tcl9.1",
            include_str!("../../../tcl-registry/tests/data/native_namespace_bindings/9.1.0.tsv"),
        ),
    ] {
        for (case, row) in expected.lines().skip(1).enumerate() {
            compare_native_namespace_case(name, case, bodies[case], row);
        }
    }
}

#[test]
fn original_byte_commands_retain_exact_boundaries_and_restore_enclosing_source() {
    crate::install_surfaces();
    // Each command of a script keeps its own source text, span and line.
    let source = "opaque \"first\";\nother \"second\"";
    let top = crate::compiled::module("tcl9.0", source).top_level;
    let boundaries = top
        .instructions
        .iter()
        .filter(|instruction| instruction.source_command_boundary.is_start())
        .collect::<Vec<_>>();
    assert_eq!(boundaries.len(), 2);
    let image = tcl_lexer::SourceImage::native(source.as_bytes());
    let plan = tcl_lexer::native_script_words_in(
        image.clone(),
        Span::new(0, u32::try_from(image.len()).unwrap()),
        tcl_lexer::LexerConfig::for_profile(tcl_dialect::DialectProfile::find("tcl9.0")),
    )
    .unwrap();
    for (instruction, command) in boundaries.iter().zip(&plan.commands) {
        assert_eq!(
            instruction.source_cmd_text.bytes(),
            &image.bytes()[command.span.as_range()]
        );
        assert_eq!(
            instruction.source_span.map(tcl_lexer::Span::start),
            Some(command.span.start())
        );
    }
    assert_eq!(boundaries[1].source_line, 2);
}

#[test]
fn retained_quoted_components_execute_but_braced_and_rewritten_values_do_not() {
    crate::install_surfaces();
    // tclsh 8.6, `proc p {x} {list "boom-$x" {boom-$x}}`: the quoted word
    // is `push1 "boom-"; loadScalar1 %v0; strcat 2`, the braced one a push
    // of `boom-$x` as written.
    let body = crate::compiled::proc_body("tcl8.6", "x", "list \"boom-$x\" {boom-$x}");
    let ops = crate::compiled::ops(&body);
    assert!(ops.contains(&Op::LOAD_SCALAR1), "{ops:?}");
    assert!(ops.contains(&Op::STR_CONCAT1), "{ops:?}");
    assert!(crate::compiled::has_literal(&body, b"boom-$x"));
}

#[test]
fn literal_script_value_retains_its_word_line_separately_from_the_command() {
    crate::install_surfaces();
    // The body word of a `proc` continued over lines keeps the line it
    // starts on (3) apart from its command's line (1).
    let source = "proc p \\\n{} \\\n{\nerror BOOM\n}";
    let top = crate::compiled::module("tcl8.6", source).top_level;
    assert!(
        top.instructions
            .iter()
            .any(|instruction| instruction.source_line == 1
                && instruction.source_value_line == Some(3)),
        "the body word push keeps its own line"
    );
}

#[test]
fn emit_assign_const_proc() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let stmt = Statement::AssignConst {
        span: sp(),
        name: "x".into(),
        value: "42".into(),
        name_braced: false,
        value_span: None,
    };
    let mut ugi = false;
    ctx.emit_stmt(&stmt, &mut ugi);
    assert!(!ugi);
    assert_eq!(opcodes(&ctx), vec![Op::PUSH1, Op::STORE_SCALAR1, Op::POP]);
}

#[test]
fn emit_assign_const_toplevel() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let stmt = Statement::AssignConst {
        span: sp(),
        name: "x".into(),
        value: "42".into(),
        name_braced: false,
        value_span: None,
    };
    let mut ugi = false;
    ctx.emit_stmt(&stmt, &mut ugi);
    assert_eq!(
        opcodes(&ctx),
        vec![Op::PUSH1, Op::PUSH1, Op::STORE_STK, Op::POP]
    );
}

#[test]
fn emit_incr_stmt() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["x"], registry.facts());
    let stmt = Statement::Incr {
        span: sp(),
        name: "x".into(),
        name_braced: false,
        amount: None,
        amount_braced: false,
        safe_on_uninit: false,
    };
    let mut ugi = false;
    ctx.emit_stmt(&stmt, &mut ugi);
    assert_eq!(opcodes(&ctx), vec![Op::INCR_SCALAR1_IMM, Op::POP]);
}

#[test]
fn emit_call_generic() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let stmt = Statement::Call {
        span: sp(),
        command: "puts".into(),
        canonical_command: None,
        args: vec!["hello".into()],
        defs: vec![],
        reads: vec![],
        reads_own_defs: false,
        safe_on_uninit: false,
        tokens: None,
        foreach_groups: None,
    };
    let mut ugi = false;
    ctx.emit_stmt(&stmt, &mut ugi);
    assert!(ugi);
    assert!(opcodes(&ctx).contains(&Op::INVOKE_STK1));
}

#[test]
fn emit_call_break_in_loop() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    ctx.break_target = Some("loop_end_0".into());
    let stmt = Statement::Call {
        span: sp(),
        command: "break".into(),
        canonical_command: None,
        args: vec![],
        defs: vec![],
        reads: vec![],
        reads_own_defs: false,
        safe_on_uninit: false,
        tokens: None,
        foreach_groups: None,
    };
    let mut ugi = false;
    ctx.emit_stmt(&stmt, &mut ugi);
    assert!(!ugi);
    assert_eq!(opcodes(&ctx), vec![Op::JUMP4]);
}

#[test]
fn plain_dispatch_keeps_loop_control_spellings_as_runtime_calls() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for command in ["break", "continue"] {
        let mut ctx = CodegenCtx::new(true, &[], registry.facts());
        ctx.plain_command_dispatch = true;
        ctx.break_target = Some("loop_end_0".into());
        ctx.continue_target = Some("loop_next_0".into());
        let stmt = Statement::Call {
            span: sp(),
            command: command.into(),
            canonical_command: None,
            args: vec![],
            defs: vec![],
            reads: vec![],
            reads_own_defs: false,
            safe_on_uninit: false,
            tokens: None,
            foreach_groups: None,
        };
        let mut used_generic_invoke = false;
        ctx.emit_stmt(&stmt, &mut used_generic_invoke);
        let ops = opcodes(&ctx);
        assert!(used_generic_invoke, "{command}: {ops:?}");
        assert!(ops.contains(&Op::INVOKE_STK1), "{command}: {ops:?}");
        assert!(!ops.contains(&Op::JUMP4), "{command}: {ops:?}");
    }
}

#[test]
fn plain_dispatch_keeps_internal_dict_loops_as_runtime_calls() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for command in ["::tcl::dict::for", "::tcl::dict::map"] {
        let mut ctx = CodegenCtx::new(true, &[], registry.facts());
        ctx.plain_command_dispatch = true;
        let stmt = Statement::Call {
            span: sp(),
            command: command.into(),
            canonical_command: None,
            args: vec!["k v".into(), "a 1".into(), "set seen $k".into()],
            defs: vec![],
            reads: vec![],
            reads_own_defs: false,
            safe_on_uninit: false,
            tokens: None,
            foreach_groups: None,
        };
        let mut used_generic_invoke = false;
        ctx.emit_stmt(&stmt, &mut used_generic_invoke);
        let ops = opcodes(&ctx);
        assert!(used_generic_invoke, "{command}: {ops:?}");
        assert!(ops.contains(&Op::INVOKE_STK1), "{command}: {ops:?}");
        assert!(
            !ops.contains(&Op::DICT_FIRST) && !ops.contains(&Op::DICT_NEXT),
            "{command} must not use builtin dict-loop opcodes: {ops:?}"
        );
    }
}

#[test]
fn emit_return_empty() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let stmt = Statement::Return {
        expr_base: None,
        tokens: None,
        span: sp(),
        value: None,
        value_word: None,
        expr: None,
        command_binding: None,
        braced: false,
    };
    let mut ugi = false;
    ctx.emit_stmt(&stmt, &mut ugi);
    assert!(opcodes(&ctx).contains(&Op::RETURN_IMM));
}

#[test]
fn emit_stmt_with_start_cmd_numbering() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let stmt = Statement::AssignConst {
        span: sp(),
        name: "x".into(),
        value: "1".into(),
        name_braced: false,
        value_span: None,
    };
    ctx.emit_stmt_with_start_cmd(&stmt, None, None);
    assert!(!opcodes(&ctx).contains(&Op::START_CMD));
    assert_eq!(ctx.cmd_index, 1);

    let stmt2 = Statement::AssignConst {
        span: sp(),
        name: "y".into(),
        value: "2".into(),
        name_braced: false,
        value_span: None,
    };
    ctx.emit_stmt_with_start_cmd(&stmt2, None, None);
    assert!(opcodes(&ctx).contains(&Op::START_CMD));
    assert_eq!(ctx.cmd_index, 2);
}

#[test]
fn emit_empty_clause() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut ugi = false;
    ctx.emit_stmt(&empty_clause_call(true), &mut ugi);
    assert_eq!(opcodes(&ctx), vec![Op::NOP, Op::NOP, Op::NOP]);
}

/// The marker identity is the typed `SyntheticMarker`, never the command
/// spelling: `<empty_clause>` — like every other marker name — is a legal
/// Tcl command name, and tclsh 8.4.20 / 8.5.19 / 8.6.16 / 9.0.4 / 9.1 all
/// run `proc <empty_clause> {} { puts hit-ec }; <empty_clause>`. An
/// unmarked call of that name must therefore be *dispatched*, not folded
/// away.
#[test]
fn an_unmarked_call_named_like_a_marker_is_still_dispatched() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut ugi = false;
    ctx.emit_stmt(&empty_clause_call(false), &mut ugi);
    let ops = opcodes(&ctx);
    assert!(
        ops.contains(&Op::INVOKE_STK1),
        "expected a real invoke, got {ops:?}"
    );
    assert!(!ops.contains(&Op::NOP), "must not fold to nops: {ops:?}");
}

#[test]
fn emit_barrier_with_command() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let stmt = Statement::Barrier {
        span: sp(),
        reason: "test".into(),
        command: "eval".into(),
        canonical_command: None,
        args: vec!["script".into()],
        tokens: None,
    };
    let mut ugi = false;
    ctx.emit_stmt(&stmt, &mut ugi);
    assert!(ugi);
    assert!(opcodes(&ctx).contains(&Op::INVOKE_STK1));
}

#[test]
fn emit_barrier_without_command() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let stmt = Statement::Barrier {
        span: sp(),
        reason: "side-effect".into(),
        command: String::new(),
        canonical_command: None,
        args: vec![],
        tokens: None,
    };
    let mut ugi = false;
    ctx.emit_stmt(&stmt, &mut ugi);
    assert!(!ugi);
    assert_eq!(opcodes(&ctx), vec![Op::NOP]);
}

#[test]
fn the_unseen_call_marker_is_not_dispatched() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let stmt = Statement::unseen_call_marker(sp());
    let mut ugi = false;
    ctx.emit_stmt(&stmt, &mut ugi);
    assert!(!ugi);
    assert_eq!(opcodes(&ctx), [] as [tcl_bytecode::Op; 0]);
}

#[test]
fn the_unseen_call_marker_keeps_the_next_command_boundary() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let first = Statement::AssignConst {
        span: sp(),
        name: "x".into(),
        value: "1".into(),
        name_braced: false,
        value_span: None,
    };
    let marker = Statement::unseen_call_marker(sp());
    let second = Statement::AssignConst {
        span: sp(),
        name: "y".into(),
        value: "2".into(),
        name_braced: false,
        value_span: None,
    };

    ctx.emit_stmt_with_start_cmd(&first, None, None);
    ctx.emit_stmt_with_start_cmd(&marker, None, None);
    ctx.emit_stmt_with_start_cmd(&second, None, None);

    assert_eq!(
        opcodes(&ctx)
            .iter()
            .filter(|&&op| op == Op::START_CMD)
            .count(),
        1,
        "only the second real command receives a startCommand boundary",
    );
    assert_eq!(ctx.cmd_index, 2, "the marker is not a source command");
}

#[test]
fn the_unseen_call_marker_under_start_cmd_does_not_advance_command_index() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let first = Statement::AssignConst {
        span: sp(),
        name: "x".into(),
        value: "1".into(),
        name_braced: false,
        value_span: None,
    };
    let marker = Statement::unseen_call_marker(sp());

    ctx.emit_stmt_with_start_cmd(&first, None, None);
    ctx.emit_stmt_under_start_cmd(&marker);

    assert_eq!(ctx.cmd_index, 1, "the marker is not a source command");
}

#[test]
fn emit_assign_expr() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["x"], registry.facts());
    let stmt = Statement::AssignExpr {
        span: sp(),
        name: "x".into(),
        name_braced: false,
        expr: ExprNode::Literal {
            text: "42".into(),
            start: 0,
            end: 2,
        },
        command_binding: Some(tcl_runtime_api::CommandBindingIdentity::new("expr", "expr")),
        expr_base: None,
        fallback_value: "[expr {42}]".into(),
    };
    let mut ugi = false;
    ctx.emit_stmt(&stmt, &mut ugi);
    assert!(opcodes(&ctx).contains(&Op::START_CMD));
    assert!(opcodes(&ctx).contains(&Op::STORE_SCALAR1));
}

#[test]
fn assign_expr_with_whole_unit_mutation_retains_the_runtime_binding() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mutations = tcl_compiler::command_binding::ModuleCommandMutations::distrust_all();
    let mut ctx = CodegenCtx::new(true, &["x"], registry.facts());
    ctx.command_bindings = Some(&mutations);
    let stmt = Statement::AssignExpr {
        span: sp(),
        name: "x".into(),
        name_braced: false,
        expr: ExprNode::Literal {
            text: "42".into(),
            start: 0,
            end: 2,
        },
        command_binding: Some(tcl_runtime_api::CommandBindingIdentity::new("expr", "expr")),
        expr_base: None,
        fallback_value: "[expr {42}]".into(),
    };

    let mut used_generic_invoke = false;
    ctx.emit_stmt(&stmt, &mut used_generic_invoke);
    let ops = opcodes(&ctx);
    assert!(
        !ops.contains(&Op::INVOKE_STK1),
        "the entered expression may stay specialised until its live boundary: {ops:?}"
    );
    assert!(
        ctx.command_binding_requirements
            .contains(&tcl_runtime_api::CommandBindingIdentity::new(
                "expr", "expr"
            )),
        "the fused expression must retain the binding that runtime revalidation protects"
    );
    assert!(ops.contains(&Op::STORE_SCALAR1));
}

#[test]
fn syntax_owned_assign_expr_ignores_command_mutation() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mutations = tcl_compiler::command_binding::ModuleCommandMutations::distrust_all();
    let mut ctx = CodegenCtx::new(true, &["x"], registry.facts());
    ctx.command_bindings = Some(&mutations);
    let stmt = Statement::AssignExpr {
        span: sp(),
        name: "x".into(),
        name_braced: false,
        expr: ExprNode::Literal {
            text: "42".into(),
            start: 0,
            end: 2,
        },
        command_binding: None,
        expr_base: None,
        fallback_value: "$(42)".into(),
    };

    let mut used_generic_invoke = false;
    ctx.emit_stmt(&stmt, &mut used_generic_invoke);
    let ops = opcodes(&ctx);
    assert!(
        !ops.contains(&Op::INVOKE_STK1),
        "syntax-owned Jim expression must remain intrinsic: {ops:?}"
    );
    assert!(ctx.command_binding_requirements.is_empty());
    assert!(ops.contains(&Op::STORE_SCALAR1));
}

#[test]
fn emit_expr_eval() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let stmt = Statement::ExprEval {
        span: sp(),
        command_binding: tcl_runtime_api::CommandBindingIdentity::new("expr", "expr"),
        expr: ExprNode::Literal {
            text: "1".into(),
            start: 0,
            end: 1,
        },
        expr_base: None,
    };
    let mut ugi = false;
    ctx.emit_stmt(&stmt, &mut ugi);
    assert!(opcodes(&ctx).contains(&Op::POP));
    assert_eq!(
        ctx.command_binding_requirements,
        [tcl_runtime_api::CommandBindingIdentity::new("expr", "expr")]
            .into_iter()
            .collect()
    );
}

#[test]
fn original_expanded_calls_keep_complete_words_and_lexical_nul_values() {
    crate::install_surfaces();
    // An expanded call keeps each word whole and its counted NUL values.
    let top =
        crate::compiled::module("tcl8.6", r#"opaque {*}"A\u0000B" "TAIL\u0000END""#).top_level;
    for expected in [b"A\xc0\x80B".as_slice(), b"TAIL\xc0\x80END".as_slice()] {
        assert!(
            crate::compiled::has_literal(&top, expected),
            "{:?}",
            top.literals.entries()
        );
    }
    let ops = crate::compiled::ops(&top);
    assert_eq!(ops.iter().filter(|op| **op == Op::EXPAND_STKTOP).count(), 1);
    assert!(ops.contains(&Op::INVOKE_EXPANDED));
}

#[test]
fn emit_expanded_call_basic() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    ctx.emit_expanded_call(
        "list head",
        &["ordinary".into(), "tail one tail two".into()],
        &[true, false, true],
        None,
    );
    let ops = opcodes(&ctx);
    assert_eq!(
        ops,
        vec![
            Op::EXPAND_START,
            Op::PUSH1,
            Op::EXPAND_STKTOP,
            Op::PUSH1,
            Op::PUSH1,
            Op::EXPAND_STKTOP,
            Op::INVOKE_EXPANDED,
            Op::POP,
        ],
        "head and tail words must use one ordered expansion path",
    );
}
