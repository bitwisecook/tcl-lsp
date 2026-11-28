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
use tcl_codegen::codegen::helpers::{SubstPart, parse_subst_template};
#[allow(unused_imports)]
use tcl_codegen::codegen::values::split_array_ref;
#[allow(unused_imports)]
use tcl_codegen::codegen::{CodegenCtx, Op, Operand, bytecode_imm};
#[allow(unused_imports)]
use tcl_compiler::ir::CommandTokens;
#[allow(unused_imports)]
use tcl_compiler::registry_invocation::compiled_local_name_value;
#[allow(unused_imports)]
use tcl_registry::hooks::InlineCodegenHookId;

use tcl_registry::CommandRegistry;

fn registry_with_custom_string_command() -> CommandRegistry {
    let mut registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let mut text = registry.get("string").expect("string spec").clone();
    text.name = "text";
    text.surface = None;
    registry.insert(text);
    registry
}

// Registry drift: inline codegen hook stamping.

/// Registry inline hooks match the supported emitter set and dispatch purpose.
const EXPECTED_INLINE_HOOKS: &[(&str, tcl_registry::hooks::InlineCodegenHookId)] = &[
    ("expr", tcl_registry::hooks::InlineCodegenHookId::Expr),
    ("incr", tcl_registry::hooks::InlineCodegenHookId::Incr),
    ("set", tcl_registry::hooks::InlineCodegenHookId::Set),
    ("string", tcl_registry::hooks::InlineCodegenHookId::String),
    ("lindex", tcl_registry::hooks::InlineCodegenHookId::Lindex),
    ("lrange", tcl_registry::hooks::InlineCodegenHookId::Lrange),
    (
        "lreplace",
        tcl_registry::hooks::InlineCodegenHookId::Lreplace,
    ),
    ("linsert", tcl_registry::hooks::InlineCodegenHookId::Linsert),
    ("regexp", tcl_registry::hooks::InlineCodegenHookId::Regexp),
    ("list", tcl_registry::hooks::InlineCodegenHookId::List),
    ("array", tcl_registry::hooks::InlineCodegenHookId::Array),
    ("catch", tcl_registry::hooks::InlineCodegenHookId::Catch),
    ("return", tcl_registry::hooks::InlineCodegenHookId::Return),
    ("error", tcl_registry::hooks::InlineCodegenHookId::Error),
    ("break", tcl_registry::hooks::InlineCodegenHookId::Break),
    (
        "continue",
        tcl_registry::hooks::InlineCodegenHookId::Continue,
    ),
    ("try", tcl_registry::hooks::InlineCodegenHookId::Try),
    ("yield", tcl_registry::hooks::InlineCodegenHookId::Yield),
    ("yieldto", tcl_registry::hooks::InlineCodegenHookId::YieldTo),
];

const EXPECTED_INLINE_SUBCOMMANDS: [(&str, &str, tcl_registry::hooks::InlineCodegenHookId); 8] = [
    (
        "info",
        "exists",
        tcl_registry::hooks::InlineCodegenHookId::InfoExists,
    ),
    (
        "info",
        "commands",
        tcl_registry::hooks::InlineCodegenHookId::InfoCommandsResolve,
    ),
    (
        "info",
        "level",
        tcl_registry::hooks::InlineCodegenHookId::InfoLevel,
    ),
    (
        "namespace",
        "current",
        tcl_registry::hooks::InlineCodegenHookId::NamespaceCurrent,
    ),
    (
        "namespace",
        "origin",
        tcl_registry::hooks::InlineCodegenHookId::NamespaceOrigin,
    ),
    (
        "namespace",
        "code",
        tcl_registry::hooks::InlineCodegenHookId::NamespaceCode,
    ),
    (
        "dict",
        "get",
        tcl_registry::hooks::InlineCodegenHookId::DictGet,
    ),
    (
        "string",
        "match",
        tcl_registry::hooks::InlineCodegenHookId::StringMatch,
    ),
];

#[test]
fn original_inline_argument_emitters_keep_lexical_nul_and_escape_values() {
    crate::install_surfaces();
    // An inline list command's literal arguments keep their lexical value:
    // `\u0000` is the counted NUL (C's modified UTF-8 `\xc0\x80`), a raw NUL
    // byte stays one byte, a braced escape stays as written. (The
    // interpreter yields no compiled unit for a procedure returning
    // `[lrange "A\u0000B" 0 end]`, so `lrange` is not among the rows.)
    use crate::compiled::{ops, proc_body};
    for release in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        for (source, operation, expected) in [
            (r#"list "A\u0000B""#, Op::LIST, b"A\xc0\x80B".as_slice()),
            (
                r#"lreplace {one two} 0 0 "A\u0000B""#,
                Op::LREPLACE4,
                b"A\xc0\x80B".as_slice(),
            ),
            (
                r#"linsert {one} 0 "A\u0000B""#,
                Op::LREPLACE4,
                b"A\xc0\x80B".as_slice(),
            ),
            (
                r#"dict get "A\u0000B" key"#,
                Op::DICT_GET,
                b"A\xc0\x80B".as_slice(),
            ),
        ] {
            let body =
                std::panic::catch_unwind(|| proc_body(release, "", &format!("return [{source}]")))
                    .unwrap_or_else(|_| panic!("{release}/{source}: not compiled"));
            // Compiled with its words, or folded to its result: never invoked.
            let ops = ops(&body);
            assert!(
                ops.contains(&operation)
                    || !ops
                        .iter()
                        .any(|op| matches!(op, Op::INVOKE_STK1 | Op::INVOKE_STK4)),
                "{release}/{source}: {ops:?}"
            );
            assert!(
                body.literals.entries().iter().any(|literal| literal
                    .bytes()
                    .windows(expected.len())
                    .any(|window| window == expected)),
                "{release}/{source}: {:?}",
                body.literals.entries()
            );
        }
    }
}

#[test]
fn original_regexp_argument_indices_survive_consumed_options() {
    crate::install_surfaces();
    // Consumed `--` and `-nocase` options do not shift which word is the
    // pattern and which the subject; neither option is pushed.
    use crate::compiled::{has_literal, ops, proc_body};
    for source in [
        r#"regexp "P\u0000AT" "S\u0000UB""#,
        r#"regexp -- "P\u0000AT" "S\u0000UB""#,
        r#"regexp -- "S\u0000UB" "S\u0000UB""#,
        r#"regexp -nocase {abc} "S\u0000UB""#,
        r#"regexp -nocase -- {abc} "S\u0000UB""#,
    ] {
        let body = proc_body("tcl8.6", "", &format!("return [{source}]"));
        assert!(has_literal(&body, b"S\xc0\x80UB"), "{source}");
        if source.contains("-nocase") {
            assert!(ops(&body).contains(&Op::STR_MATCH), "{source}");
            assert!(has_literal(&body, b"*abc*"), "{source}");
        } else {
            assert!(ops(&body).contains(&Op::REGEXP), "{source}");
            let pattern = if source.contains("P\\u0000AT") {
                b"P\xc0\x80AT".as_slice()
            } else {
                b"S\xc0\x80UB".as_slice()
            };
            assert!(has_literal(&body, pattern), "{source}");
        }
        assert!(
            !has_literal(&body, b"--") && !has_literal(&body, b"-nocase"),
            "{source}"
        );
    }
}

#[test]
fn original_argument_ordinals_keep_worker_prefixes_and_derived_heads_separate() {
    crate::install_surfaces();
    // `array names` compiles to an invoke of its worker, with the original
    // argument value kept after the derived head.
    use crate::compiled::{has_literal, ops, proc_body};
    let body = proc_body("tcl8.6", "", r#"return [array names "A\u0000B" pattern]"#);
    assert!(
        has_literal(&body, b"A\xc0\x80B"),
        "{:?}",
        body.literals.entries()
    );
    assert!(ops(&body).contains(&Op::INVOKE_STK1), "{:?}", ops(&body));
    assert!(
        has_literal(&body, b"::tcl::array::names"),
        "{:?}",
        body.literals.entries()
    );
}

#[test]
fn coroutine_emitters_preserve_native_namespace_and_expansion_segments() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.1").commands();
    let mut ctx = CodegenCtx::new(true, &[], registry);
    ctx.emit_inline_cmd_subst("[yield]");
    assert!(
        ctx.instructions
            .iter()
            .any(|instruction| instruction.op == Op::YIELD)
    );
    let mut ctx = CodegenCtx::new(true, &["relay"], registry);
    ctx.emit_inline_cmd_subst("[yieldto {*}$relay tail]");
    let ops = ctx
        .instructions
        .iter()
        .map(|instruction| instruction.op)
        .collect::<Vec<_>>();
    assert_eq!(ops.first(), Some(&Op::CURRENT_NAMESPACE), "{ops:?}");
    assert!(ops.contains(&Op::LIST_CONCAT), "{ops:?}");
    assert_eq!(ops.last(), Some(&Op::YIELD_TO_INVOKE), "{ops:?}");
    assert!(!ops.contains(&Op::INVOKE_EXPANDED), "{ops:?}");
    let old = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let mut ctx = CodegenCtx::new(true, &["relay"], old);
    ctx.emit_inline_cmd_subst("[yieldto {*}$relay tail]");
    assert!(
        ctx.instructions
            .iter()
            .any(|instruction| instruction.op == Op::INVOKE_EXPANDED)
    );
    assert!(
        !ctx.instructions
            .iter()
            .any(|instruction| instruction.op == Op::YIELD_TO_INVOKE)
    );
}

#[test]
fn tailcall_value_emission_retains_native_namespace_and_original_words() {
    crate::install_surfaces();
    // A value-position `tailcall` keeps its result, and passes its namespace
    // and both words, the braced one as a literal.
    use crate::compiled::{has_literal, ops, proc_body};
    for (release, opcode) in [
        ("tcl8.6", Op::TAILCALL),
        ("tcl9.0", Op::TAILCALL),
        ("tcl9.1", Op::TAILCALL4),
    ] {
        let body = proc_body(release, "", "list [tailcall target {$literal}]");
        let ops = ops(&body);
        let call = ops.iter().position(|op| *op == opcode);
        assert!(call.is_some(), "{release}: {ops:?}");
        assert!(has_literal(&body, b"$literal"));
        assert!(
            !ops[call.unwrap()..].contains(&Op::POP),
            "the value bridge must not discard the result: {ops:?}"
        );
        assert!(
            ops[..call.unwrap()]
                .iter()
                .filter(|op| matches!(op, Op::PUSH1 | Op::PUSH4 | Op::CURRENT_NAMESPACE))
                .count()
                >= 3,
            "{release}: the namespace and both words reach the call: {ops:?}"
        );
    }
}

#[test]
fn tailcall_empty_and_expanded_native_lists_are_selected_only_in_91() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.1").commands();
    for text in ["[tailcall]", "[tailcall {*}$args tail]"] {
        let mut ctx = CodegenCtx::new(true, &["args"], registry);
        ctx.emit_inline_cmd_subst(text);
        let ops = ctx
            .instructions
            .iter()
            .map(|instruction| instruction.op)
            .collect::<Vec<_>>();
        assert_eq!(ops.first(), Some(&Op::CURRENT_NAMESPACE), "{text}: {ops:?}");
        assert_eq!(ops.last(), Some(&Op::TAILCALL_LIST), "{text}: {ops:?}");
        assert!(!ops.contains(&Op::INVOKE_EXPANDED));
    }
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let mut ctx = CodegenCtx::new(true, &["args"], registry);
    ctx.emit_inline_cmd_subst("[tailcall {*}$args]");
    assert!(
        ctx.instructions
            .iter()
            .any(|instruction| instruction.op == Op::INVOKE_EXPANDED)
    );
    assert!(
        !ctx.instructions
            .iter()
            .any(|instruction| instruction.op == Op::TAILCALL_LIST)
    );
}

#[test]
fn compiled_error_retains_optional_original_values_and_operation_context() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let mut ctx = CodegenCtx::new(true, &[], registry);
    ctx.emit_inline_cmd_subst("[error {$literal} {INFO} {CUSTOM CODE}]");
    assert!(
        ctx.literals
            .entries()
            .iter()
            .any(|literal| literal == "$literal")
    );
    assert!(
        ctx.literals
            .entries()
            .iter()
            .any(|literal| literal == "-errorinfo")
    );
    assert!(
        ctx.literals
            .entries()
            .iter()
            .any(|literal| literal == "-errorcode")
    );
    assert!(
        ctx.instructions
            .iter()
            .any(|instruction| instruction.op == Op::LIST
                && instruction.operands == [Operand::Imm(4)])
    );
    let error = ctx.instructions.last().unwrap();
    assert_eq!(error.op, Op::RETURN_IMM);
    assert_eq!(error.operands, [Operand::Imm(1), Operand::Imm(0)]);
    assert!(matches!(
        error.error_stack_context,
        Some(tcl_bytecode::ErrorStackContext::ReturnImmediate { .. })
    ));
}

#[test]
fn original_native_operation_range_survives_argv_worker_replacement() {
    crate::install_surfaces();
    use tcl_runtime_api::CompileService;
    for (dialect, source, opcode) in [
        (
            "tcl8.6",
            "namespace origin [rename ::tcl::namespace::origin savedOrigin]",
            Op::ORIGIN_CMD,
        ),
        (
            "tcl9.0",
            "namespace origin [rename ::tcl::namespace::origin savedOrigin]",
            Op::ORIGIN_CMD,
        ),
        (
            "tcl9.1",
            "namespace origin [rename ::tcl::namespace::origin savedOrigin]",
            Op::ORIGIN_CMD,
        ),
        (
            "tcl9.1",
            "set x X; lappend x {*}[rename lappend savedAppend]",
            Op::LAPPEND_LIST,
        ),
    ] {
        let profile = tcl_registry::model::ingress::resolve_environment(dialect).unit_profile();
        let service = tcl_codegen::compile_service::BytecodeCompileService::for_profile(profile);
        let (_native_owner, entry) = crate::test_support::captured_native_entry_with_owner(profile);
        let module = service
            .compile_procedure_with_entry(
                tcl_runtime_api::ProcedureCompileTarget {
                    source,
                    namespace: "::",
                    parameters: &[],
                },
                profile,
                &entry,
                tcl_runtime_api::ProcedureDispatch::Optimised,
            )
            .unwrap();
        let instructions = &module.top_level_body.instructions;
        let operation = instructions
            .iter()
            .position(|instruction| instruction.op == opcode)
            .unwrap_or_else(|| panic!("{dialect}: missing original {opcode:?}: {source}"));
        assert!(
            instructions[..=operation].iter().any(|instruction| {
                instruction
                    .native_operation_selections
                    .iter()
                    .any(|selection| {
                        selection.source
                            == source
                                .split_once("; ")
                                .map_or(source, |(_, command)| command)
                            && selection.guard
                                == tcl_runtime_api::CommandBindingGuard::BeforeArguments
                            && selection.requirements.iter().all(|required| {
                                required.guard
                                    == tcl_runtime_api::CommandBindingGuard::BeforeArguments
                            })
                    })
            }),
            "{dialect}: {source}"
        );
    }
}

#[test]
fn namespace_code_literal_builder_is_shared_by_every_result_context() {
    crate::install_surfaces();
    use tcl_runtime_api::CompileService;
    for dialect in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let profile = tcl_registry::model::ingress::resolve_environment(dialect).unit_profile();
        let service = tcl_codegen::compile_service::BytecodeCompileService::for_profile(profile);
        let (_native_owner, entry) =
            crate::test_support::captured_native_namespace_entry_with_owner(profile, "::receiver");
        for source in [
            "namespace code {my tick}",
            "set result [namespace code {my tick}]",
            "return [namespace code {my tick}]",
            "catch {namespace code {my tick}} result",
            "try {error FAIL} on error {message options} {namespace code {my tick}}",
        ] {
            let module = service
                .compile_procedure_with_entry(
                    tcl_runtime_api::ProcedureCompileTarget {
                        source,
                        namespace: "::receiver",
                        parameters: &[],
                    },
                    profile,
                    &entry,
                    tcl_runtime_api::ProcedureDispatch::Optimised,
                )
                .unwrap();
            let count = module
                .top_level_body
                .instructions
                .iter()
                .filter(|instruction| instruction.op == Op::CURRENT_NAMESPACE)
                .count();
            assert_eq!(
                count,
                usize::from(matches!(dialect, "tcl8.6" | "tcl9.0" | "tcl9.1")),
                "{dialect}: {source}"
            );
        }
        for source in [
            "namespace code [list my tick]",
            "namespace code {::namespace inscope :: my}",
        ] {
            let module = service
                .compile_procedure_with_entry(
                    tcl_runtime_api::ProcedureCompileTarget {
                        source,
                        namespace: "::receiver",
                        parameters: &[],
                    },
                    profile,
                    &entry,
                    tcl_runtime_api::ProcedureDispatch::Optimised,
                )
                .unwrap();
            assert!(
                !module
                    .top_level_body
                    .instructions
                    .iter()
                    .any(|instruction| instruction.op == Op::CURRENT_NAMESPACE),
                "{dialect}: {source}"
            );
        }
    }
}

#[test]
fn namespace_origin_opcode_is_shared_by_every_result_context() {
    crate::install_surfaces();
    use tcl_runtime_api::CompileService;
    for dialect in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let profile = tcl_registry::model::ingress::resolve_environment(dialect).unit_profile();
        let service = tcl_codegen::compile_service::BytecodeCompileService::for_profile(profile);
        let (_native_owner, entry) = crate::test_support::captured_native_entry_with_owner(profile);
        for source in [
            "namespace origin target",
            "set result [namespace origin target]",
            "return [namespace origin target]",
            "catch {namespace origin target} result",
            "try {error FAIL} on error {message options} {namespace origin target}",
        ] {
            let module = service
                .compile_procedure_with_entry(
                    tcl_runtime_api::ProcedureCompileTarget {
                        source,
                        namespace: "::",
                        parameters: &[],
                    },
                    profile,
                    &entry,
                    tcl_runtime_api::ProcedureDispatch::Optimised,
                )
                .unwrap();
            let count = module
                .top_level_body
                .instructions
                .iter()
                .filter(|instruction| instruction.op == Op::ORIGIN_CMD)
                .count();
            assert_eq!(
                count,
                usize::from(matches!(dialect, "tcl8.6" | "tcl9.0" | "tcl9.1")),
                "{dialect}: {source}"
            );
        }
    }
}

#[test]
fn current_namespace_emission_requires_its_actual_native_compiler_hook() {
    crate::install_surfaces();
    use tcl_runtime_api::CompileService;
    for dialect in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let profile = tcl_registry::model::ingress::resolve_environment(dialect).unit_profile();
        let service = tcl_codegen::compile_service::BytecodeCompileService::for_profile(profile);
        let (_native_owner, entry) = crate::test_support::captured_native_entry_with_owner(profile);
        let module = service
            .compile_procedure_with_entry(
                tcl_runtime_api::ProcedureCompileTarget {
                    source: "set result [namespace current]",
                    namespace: "::",
                    parameters: &[],
                },
                profile,
                &entry,
                tcl_runtime_api::ProcedureDispatch::Optimised,
            )
            .unwrap();
        let selected = module
            .top_level_body
            .instructions
            .iter()
            .any(|instruction| instruction.op == Op::CURRENT_NAMESPACE);
        assert_eq!(
            selected,
            matches!(dialect, "tcl8.6" | "tcl9.0" | "tcl9.1"),
            "{dialect}"
        );
        let statement = service
            .compile_procedure_with_entry(
                tcl_runtime_api::ProcedureCompileTarget {
                    source: "namespace current",
                    namespace: "::",
                    parameters: &[],
                },
                profile,
                &entry,
                tcl_runtime_api::ProcedureDispatch::Optimised,
            )
            .unwrap();
        assert_eq!(
            statement
                .top_level_body
                .instructions
                .iter()
                .any(|instruction| instruction.op == Op::CURRENT_NAMESPACE),
            selected,
            "statement: {dialect}",
        );
    }
}

/// A value-position `[expr {…}]` is re-parsed here, and must be re-parsed
/// under the compile dialect: dialect-blind, an iRules word operator lexes
/// as a function name, the parse falls back to `ExprNode::Raw`, and codegen
/// pushes the source text for a second dialect-blind parse in the VM —
/// which returns the text itself rather than evaluating the operator.
#[test]
fn inline_expr_subst_parses_under_the_compile_dialect() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::irules();
    let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
    let mut ctx = CodegenCtx::new(true, &["x"], registry);
    ctx.dialect =
        Some(tcl_registry::model::ingress::resolve_environment(profile.name).analyser_profile());
    ctx.emit_inline_cmd_subst("[expr {$x contains \"a\"}]");
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::IRULE_CONTAINS), "{ops:?}");
}

/// Public codegen consumers may supply a profile-projected registry
/// without separately setting the optional module dialect. Nested source
/// must still follow that registry's grammar rather than ambient Tcl.
#[test]
fn inline_cmd_subst_expansion_uses_the_profiled_registry_grammar() {
    crate::install_surfaces();
    let f5_registry = tcl_registry::model::ingress::static_context_for_profile(
        tcl_dialect::DialectProfile::irules(),
    )
    .commands();
    let mut f5 = CodegenCtx::new(true, &["head"], f5_registry);
    assert!(f5.dialect.is_none());
    f5.emit_inline_cmd_subst("[{*}$head ordinary]");
    let f5_ops: Vec<Op> = f5
        .instructions
        .iter()
        .map(|instruction| instruction.op)
        .collect();
    assert!(!f5_ops.contains(&Op::EXPAND_STKTOP), "{f5_ops:?}");
    assert!(!f5_ops.contains(&Op::INVOKE_EXPANDED), "{f5_ops:?}");

    let modern_profile =
        tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile();
    let modern_registry =
        tcl_registry::model::ingress::static_context_for_profile(modern_profile).commands();
    let mut modern = CodegenCtx::new(true, &["head"], modern_registry);
    assert!(modern.dialect.is_none());
    modern.emit_inline_cmd_subst("[{*}$head ordinary]");
    let modern_ops: Vec<Op> = modern
        .instructions
        .iter()
        .map(|instruction| instruction.op)
        .collect();
    assert!(modern_ops.contains(&Op::EXPAND_STKTOP), "{modern_ops:?}");
    assert!(modern_ops.contains(&Op::INVOKE_EXPANDED), "{modern_ops:?}");
}

/// The same site's release axis: an operator the target release lacks is
/// not specialised at all, so the VM raises the interpreter's own
/// diagnostic instead of executing an opcode 8.4 has no grammar for.
#[test]
fn inline_expr_subst_respects_the_target_release() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();

    let mut old = CodegenCtx::new(true, &[], &registry);
    old.dialect =
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile());
    old.emit_inline_cmd_subst("[expr {2 ** 3}]");
    let ops: Vec<Op> = old.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::EXPR_STK), "{ops:?}");
    assert!(old.literals.entries().iter().any(|l| l == "2 ** 3"));

    let mut modern = CodegenCtx::new(true, &[], &registry);
    modern.dialect =
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile());
    modern.emit_inline_cmd_subst("[expr {2 ** 3}]");
    let ops: Vec<Op> = modern.instructions.iter().map(|i| i.op).collect();
    assert!(!ops.contains(&Op::EXPR_STK), "{ops:?}");
    assert!(modern.literals.entries().iter().any(|l| l == "8"));
}

#[test]
fn unavailable_configured_word_projection_keeps_the_actual_script_for_eval() {
    crate::install_surfaces();
    // Jim's file grammar has no word projection for `"a"b`, so the command
    // substitution is evaluated as the script it is.
    let registry = tcl_registry::model::ingress::static_context_for("jimtcl").commands();
    let mut context = CodegenCtx::new(false, &[], registry);
    context.dialect = registry.profile();
    context.emit_inline_cmd_subst(r#"[capture "a"b]"#);
    assert!(
        context
            .instructions
            .iter()
            .any(|instruction| instruction.op == Op::EVAL_STK)
    );
    assert_eq!(context.literals.entries(), &[r#"capture "a"b"#.to_owned()]);
    assert!(context.command_binding_requirements.is_empty());
}

// emit_cmd_subst_arg.

#[test]
fn emit_arg_literal() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    ctx.emit_cmd_subst_arg("hello", false);
    assert_eq!(ctx.instructions[0].op, Op::PUSH1);
}

#[test]
fn emit_braced_arg_as_exact_verbatim_literal() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.emit_cmd_subst_arg("{}", true);
    assert_eq!(ctx.instructions[0].op, Op::PUSH1);
    assert_eq!(
        ctx.instructions[0].literal_rep,
        tcl_bytecode::LiteralRep::Verbatim
    );
    assert_eq!(ctx.literals.entries(), &["{}".to_owned()]);

    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.emit_cmd_subst_arg("$x", true);
    assert_eq!(ctx.instructions[0].op, Op::PUSH1);
    assert_eq!(
        ctx.instructions[0].literal_rep,
        tcl_bytecode::LiteralRep::Verbatim
    );
    assert_eq!(ctx.literals.entries(), &["$x".to_owned()]);
}

#[test]
fn emit_arg_var_ref() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["x"], &registry);
    ctx.emit_cmd_subst_arg("${x}", false);
    assert_eq!(ctx.instructions[0].op, Op::LOAD_SCALAR1);
}

// emit_generic_cmd_subst.

#[test]
fn emit_generic_simple() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    ctx.emit_generic_cmd_subst("puts", &[("hello".into(), false)]);
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert_eq!(ops, vec![Op::PUSH1, Op::PUSH1, Op::INVOKE_STK1]);
}

// emit_inline_cmd_subst.

#[test]
fn inline_expr() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    // A variable operand keeps the ADD opcode; a constant `1+2` would be
    // folded to a single push by the codegen-time expr const-folder.
    ctx.emit_inline_cmd_subst("[expr {$x+2}]");
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::ADD));
}

#[test]
fn inline_incr_proc() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["x"], &registry);
    ctx.emit_inline_cmd_subst("[incr x]");
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::INCR_SCALAR1_IMM));
}

#[test]
fn inline_incr_braced_amount_does_not_evaluate_its_command_text() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for local in [true, false] {
        let mut ctx = CodegenCtx::new(local, &["x"], &registry);
        ctx.emit_inline_cmd_subst("[incr x {[set ::seen 4]}]");
        assert!(
            ctx.literals
                .entries()
                .iter()
                .any(|literal| literal == "[set ::seen 4]")
        );
        assert!(!ctx.instructions.iter().any(|instruction| matches!(
            instruction.op,
            Op::LOAD_SCALAR1 | Op::LOAD_STK | Op::INVOKE_STK1 | Op::INVOKE_STK4
        )));
        assert!(ctx.instructions.iter().any(|instruction| instruction.op
            == if local {
                Op::INCR_SCALAR1
            } else {
                Op::INCR_STK
            }));
    }
}

#[test]
fn inline_string_length() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.emit_inline_cmd_subst("[string length ${x}]");
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::STR_LEN));
}

#[test]
fn registry_hook_alone_does_not_capture_a_generic_string_fallback() {
    crate::install_surfaces();
    let registry = registry_with_custom_string_command();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.emit_inline_cmd_subst("[text is integer -failindex fi 1.5]");
    assert!(
        ctx.instructions
            .iter()
            .any(|instruction| { matches!(instruction.op, Op::INVOKE_STK1 | Op::INVOKE_STK4) })
    );
    assert!(
        ctx.literals
            .entries()
            .iter()
            .any(|literal| literal == "text")
    );
    assert!(ctx.literals.entries().iter().any(|literal| literal == "is"));
    assert!(
        !ctx.literals
            .entries()
            .iter()
            .any(|literal| literal == "string")
    );
    assert!(
        ctx.instructions
            .iter()
            .all(|instruction| instruction.entered_command.is_none())
    );
    assert!(ctx.command_binding_requirements.is_empty());
}

#[test]
fn registry_hook_alone_does_not_turn_a_named_string_call_into_a_token_capture() {
    crate::install_surfaces();
    let registry = registry_with_custom_string_command();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.emit_inline_cmd_subst("[text equal -nocase a A]");
    assert!(
        ctx.instructions
            .iter()
            .any(|instruction| { matches!(instruction.op, Op::INVOKE_STK1 | Op::INVOKE_STK4) })
    );
    assert!(ctx.instructions.iter().all(|instruction| {
        instruction.op != Op::INVOKE_REPLACE && instruction.entered_command.is_none()
    }));
    assert!(
        ctx.literals
            .entries()
            .iter()
            .any(|literal| literal == "text")
    );
    assert!(ctx.command_binding_requirements.is_empty());
}

#[test]
fn a_statement_hook_declines_an_unproved_named_string_invocation() {
    crate::install_surfaces();
    let registry = registry_with_custom_string_command();
    let args = vec!["equal", "-nocase", "a", "A"]
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    let mut used_generic_invoke = false;
    assert!(!tcl_codegen::codegen::emitter::bytecoded::try_bytecoded(
        &mut ctx,
        "text",
        &args,
        &mut used_generic_invoke
    ));
    assert!(!used_generic_invoke);
    assert_eq!(ctx.instructions, [] as [tcl_bytecode::Instruction; 0]);
    assert!(ctx.command_binding_requirements.is_empty());
}

#[test]
fn inline_list() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.emit_inline_cmd_subst("[list a b c]");
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::LIST));
}

#[test]
fn inline_multicommand_falls_back() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.emit_inline_cmd_subst("[set x 1; set y 2]");
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::EVAL_STK));
}

// Regression: label reconstruction in string equal/compare.

/// `string equal` in non-proc context with a nested command
/// substitution in one arg. The nested substitution allocates
/// labels (via `fresh_label`), so if the fast-path reconstructed
/// the end-label name from `label_counter - 1` it would resolve
/// to a different label.
#[test]
fn inline_string_equal_nested_cmd_label_resolves() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    // Nested `[expr ...]` does not allocate labels, but nested
    // `[array names ...]` wraps in a startCommand, which does.
    ctx.emit_inline_cmd_subst("[string equal [array names a] foo]");
    let ctx = ctx.into_function_asm(String::new());
    // Build expected: the startCommand end label should resolve
    // to the `STR_EQ` position (or later), not a dangling index.
    let has_str_eq = ctx.instructions.iter().any(|i| i.op == Op::STR_EQ);
    assert!(has_str_eq, "expected STR_EQ in output");
    // All Label operands must resolve (i.e. exist in the labels).
    for instr in &ctx.instructions {
        for op in &instr.operands {
            if let Operand::Label(l) = op {
                assert!(
                    ctx.labels.contains_key(l),
                    "unresolved label {l:?} in {:?}",
                    instr.op
                );
            }
        }
    }
}

#[test]
fn inline_string_compare_nested_cmd_label_resolves() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    ctx.emit_inline_cmd_subst("[string compare [array names a] foo]");
    let ctx = ctx.into_function_asm(String::new());
    let has_str_cmp = ctx.instructions.iter().any(|i| i.op == Op::STR_CMP);
    assert!(has_str_cmp, "expected STR_CMP in output");
    for instr in &ctx.instructions {
        for op in &instr.operands {
            if let Operand::Label(l) = op {
                assert!(
                    ctx.labels.contains_key(l),
                    "unresolved label {l:?} in {:?}",
                    instr.op
                );
            }
        }
    }
}

// Specialised value-emission paths.

#[test]
fn try_list_expand_concat_matches_two_vars() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    assert!(ctx.try_list_expand_concat("[list {*}$a {*}$b]"));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    // push "a"; loadStk; push "b"; loadStk; listConcat
    assert_eq!(
        ops,
        vec![
            Op::PUSH1,
            Op::LOAD_STK,
            Op::PUSH1,
            Op::LOAD_STK,
            Op::LIST_CONCAT,
        ]
    );
}

#[test]
fn list_expand_concat_keeps_configured_whole_scalar_words() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for (source, names) in [
        (
            "[list {*}${with space} {*}${$literal}]",
            ["with space", "$literal"],
        ),
        ("[list {*}${::N::value} {*}${}]", ["::N::value", ""]),
    ] {
        let mut context = CodegenCtx::new(false, &[], &registry);
        assert!(context.try_list_expand_concat(source), "{source}");
        for name in names {
            assert!(
                context
                    .literals
                    .entries()
                    .iter()
                    .any(|literal| literal == name)
            );
        }
        assert_eq!(context.instructions.last().unwrap().op, Op::LIST_CONCAT);
        assert_eq!(context.command_binding_requirements.len(), 1);
    }
    for source in [
        "[list{*}$a {*}$b]",
        "[list {*}$a {*}$b; missing]",
        "[list {*}$array(key) {*}$b]",
        "[list {*}${array(key)} {*}$b]",
        "[list {*}$a-tail {*}$b]",
        "[list {*}{$a} {*}$b]",
    ] {
        let mut context = CodegenCtx::new(false, &[], &registry);
        assert!(!context.try_list_expand_concat(source), "{source}");
        assert_eq!(context.instructions, [] as [tcl_bytecode::Instruction; 0]);
        assert!(context.command_binding_requirements.is_empty());
    }
    let source = "[list {*}${a{b}c} {*}$other]";
    for (style, expected) in [
        (tcl_dialect::BracedVarStyle::FirstClose, false),
        (tcl_dialect::BracedVarStyle::Tcl9Nesting, true),
    ] {
        let mut context = CodegenCtx::new(false, &[], &registry);
        context.dialect = tcl_dialect::DialectProfile::find(match style {
            tcl_dialect::BracedVarStyle::Tcl9Nesting => "tcl9.0",
            _ => "tcl8.6",
        });
        assert_eq!(context.lexer_config().braced_var, style);
        assert_eq!(context.try_list_expand_concat(source), expected);
    }
    let mut context = CodegenCtx::new(false, &[], &registry);
    // 8.4 has no argument expansion.
    context.dialect = tcl_dialect::DialectProfile::find("tcl8.4");
    assert!(!context.lexer_config().expand_syntax);
    assert!(!context.try_list_expand_concat("[list {*}$a {*}$b]"));
    assert_eq!(context.instructions, [] as [tcl_bytecode::Instruction; 0]);
    assert!(context.command_binding_requirements.is_empty());
}

#[test]
fn try_list_expand_concat_rejects_single_var() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    assert!(!ctx.try_list_expand_concat("[list {*}$a]"));
    assert_eq!(ctx.instructions, [] as [tcl_bytecode::Instruction; 0]);
}

#[test]
fn try_list_expand_concat_rejects_three_vars() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    assert!(!ctx.try_list_expand_concat("[list {*}$a {*}$b {*}$c]"));
}

#[test]
fn try_list_expand_concat_rejects_non_expanded_arg() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    // Literal first arg without {*} prefix — falls back to generic path.
    assert!(!ctx.try_list_expand_concat("[list a {*}$b]"));
}

#[test]
fn list_expand_concat_requires_the_owned_registry_list_hook() {
    crate::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    let mut list = registry.get("list").expect("list spec").clone();
    list.inline_codegen_hook = Some(InlineCodegenHookId::Expr);
    registry.insert(list);

    let mut ctx = CodegenCtx::new(false, &[], &registry);
    assert!(!ctx.try_list_expand_concat("[list {*}$a {*}$b]"));
    assert_eq!(ctx.instructions, [] as [tcl_bytecode::Instruction; 0]);
    assert_eq!(ctx.command_binding_requirements.len(), 0);
}

#[test]
fn try_inline_list_without_target_emits_break_as_literal() {
    crate::install_surfaces();
    // When `[list ... [break] ...]` appears without
    // a loop target in scope, the pattern still claims the value
    // and emits `[break]` as a literal list element. The generic
    // fallback is never reached.
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    assert!(ctx.try_inline_list_with_break_continue("[list a [break] c]"));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    // No JUMP4 since no break target.
    assert!(!ops.contains(&Op::JUMP4));
    // Still emits LIST N at the end.
    assert!(ops.contains(&Op::LIST));
}

#[test]
fn try_inline_list_with_break_emits_jump_to_target() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.break_target = Some("loop_break_1".into());
    assert!(ctx.try_inline_list_with_break_continue("[list a [break] c]"));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    // push "a"; startCommand; pop; jump4 break_target; push "c"; list 3
    assert!(ops.contains(&Op::JUMP4), "expected JUMP4, got {ops:?}");
    assert!(
        ops.contains(&Op::START_CMD),
        "expected START_CMD, got {ops:?}"
    );
    assert!(ops.contains(&Op::LIST), "expected LIST, got {ops:?}");
    for name in ["list", "break"] {
        assert!(
            ctx.command_binding_requirements
                .contains(&tcl_runtime_api::CommandBindingIdentity::new(name, name)),
            "missing {name} dependency"
        );
    }
}

#[test]
fn inline_list_control_requires_owned_registry_control_hooks() {
    crate::install_surfaces();
    for (command, source, target_break) in [
        ("break", "[list a [break] c]", true),
        ("continue", "[list a [continue] c]", false),
    ] {
        let mut registry = CommandRegistry::build_default();
        let mut control = registry.get(command).expect("control spec").clone();
        control.inline_codegen_hook = Some(InlineCodegenHookId::Error);
        registry.insert(control);

        let mut ctx = CodegenCtx::new(true, &[], &registry);
        if target_break {
            ctx.break_target = Some("loop_break_1".into());
        } else {
            ctx.continue_target = Some("loop_continue_1".into());
        }
        assert!(
            !ctx.try_inline_list_with_break_continue(source),
            "owned {command} hook must control the jump specialisation"
        );
        assert_eq!(ctx.instructions.len(), 0, "partial emission for {command}");
        assert_eq!(ctx.command_binding_requirements.len(), 0);
    }
}

#[test]
fn try_inline_list_without_break_returns_false() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.break_target = Some("loop_break_1".into());
    // No [break]/[continue] inside — should not match.
    assert!(!ctx.try_inline_list_with_break_continue("[list a b c]"));
}

/// `lrange` with non-literal indices must not push the list arg
/// twice when falling back to the generic invoke path.
#[test]
fn inline_lrange_variable_indices_no_double_push() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["lst", "a", "b"], &registry);
    ctx.emit_inline_cmd_subst("[lrange ${lst} ${a} ${b}]");
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    // Should be: push "lrange"; load lst; load a; load b; invokeStk1 4
    // → 1 push, 3 loads, 1 invoke. NOT: load lst; push "lrange"; ...
    let load_count = ops
        .iter()
        .filter(|o| matches!(o, Op::LOAD_SCALAR1 | Op::LOAD_SCALAR4))
        .count();
    assert_eq!(load_count, 3, "expected 3 var loads, got {ops:?}");
    let invoke_count = ops.iter().filter(|o| **o == Op::INVOKE_STK1).count();
    assert_eq!(invoke_count, 1, "expected one invokeStk1, got {ops:?}");
}

#[test]
fn inline_lrange_end_plus_n_falls_back_to_non_imm() {
    crate::install_surfaces();
    // An `end+N` index is left to the opcode that reads it at run time:
    // 8.4 to 8.6 sum it with `end` in an `int`, which a long enough value
    // wraps, so the emitter does not fix it as LIST_RANGE_IMM.
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["lst"], &registry);
    ctx.emit_inline_cmd_subst("[lrange ${lst} 0 end+1]");
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(
        !ops.contains(&Op::LIST_RANGE_IMM),
        "end+1 must not emit LIST_RANGE_IMM, got {ops:?}",
    );
}

#[test]
fn inline_lrange_end_uses_imm() {
    crate::install_surfaces();
    // A plain `end` index is valid and still takes the fast immediate path.
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["lst"], &registry);
    ctx.emit_inline_cmd_subst("[lrange ${lst} 0 end]");
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(
        ops.contains(&Op::LIST_RANGE_IMM),
        "end should use LIST_RANGE_IMM, got {ops:?}",
    );
}

#[test]
fn registry_inline_hook_stamping_matches_previous_hardcoded_dispatch() {
    crate::install_surfaces();
    use tcl_registry::hooks::InlineCodegenHookId as H;
    let registry = CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl9.1").analyser_profile(),
    );
    let expected = EXPECTED_INLINE_HOOKS;
    for (name, hook) in expected {
        assert_eq!(
            registry.get(name).and_then(|s| s.inline_codegen_hook),
            Some(*hook),
            "{name} must carry the {hook:?} inline hook"
        );
    }
    // Subcommand-keyed hooks.
    assert_eq!(
        registry
            .get("info")
            .and_then(|s| s.subcommand("exists"))
            .and_then(|s| s.inline_codegen_hook),
        Some(H::InfoExists)
    );
    assert_eq!(
        registry
            .get("dict")
            .and_then(|s| s.subcommand("get"))
            .and_then(|s| s.inline_codegen_hook),
        Some(H::DictGet)
    );
    assert_eq!(
        registry
            .get("string")
            .and_then(|s| s.subcommand("match"))
            .and_then(|s| s.inline_codegen_hook),
        Some(H::StringMatch)
    );
    // The `string` subcommands 8.6 gave compile procedures carry their
    // hooks as windows from that release.
    for (sub, hook) in [
        ("is", H::StringIs),
        ("replace", H::StringReplace),
        ("trim", H::StringTrim),
        ("trimleft", H::StringTrimLeft),
        ("trimright", H::StringTrimRight),
    ] {
        let windows = registry
            .get("string")
            .and_then(|s| s.subcommand(sub))
            .map_or_default(|s| s.inline_codegen_hook_windows);
        assert_eq!(
            windows.iter().map(|w| w.value).collect::<Vec<_>>(),
            [hook],
            "string {sub}"
        );
    }
    let expected_subcommands = EXPECTED_INLINE_SUBCOMMANDS;
    for (command, member, hook) in expected_subcommands {
        assert_eq!(
            registry
                .get(command)
                .and_then(|spec| spec.subcommand(member))
                .and_then(|sub| sub.inline_codegen_hook),
            Some(hook),
            "{command} {member}",
        );
    }
    // Stamping any further hook requires extending this audited inventory.
    let expected_cmds: std::collections::HashSet<&str> = expected.iter().map(|(n, _)| *n).collect();
    let names: Vec<String> = registry.command_names().map(str::to_owned).collect();
    for name in &names {
        let Some(spec) = registry.get(name) else {
            continue;
        };
        if spec.inline_codegen_hook.is_some() {
            assert!(
                expected_cmds.contains(name.as_str()),
                "unexpected command-level inline hook on {name}"
            );
        }
        for sub in spec.subcommands {
            if sub.inline_codegen_hook.is_some() {
                assert!(
                    expected_subcommands.iter().any(|(command, member, hook)| {
                        name == command
                            && sub.name == *member
                            && sub.inline_codegen_hook == Some(*hook)
                    }),
                    "unexpected subcommand-level inline hook on {name} {}",
                    sub.name
                );
            }
        }
    }
}

/// Catch-body-only hooks use generic invocation in value position.
#[test]
fn catch_body_only_hooks_stay_generic_in_value_position() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.emit_inline_cmd_subst("[break]");
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(
        !ops.contains(&Op::BREAK),
        "no inline break in value position"
    );
    assert!(ops.contains(&Op::INVOKE_STK1), "generic invoke expected");
}

#[test]
fn a_literal_insert_index_past_int_is_respelt_where_the_release_compiles_it() {
    crate::install_surfaces();
    // tclsh 8.6.18: `linsert $l end+2147483647 X` in a proc appends, as
    // `TclCompileLinsertCmd` encodes the index after the end; read at run
    // time it wraps and prepends. The VM's `LREPLACE4` reads its index at
    // run time, so a compiled command pushes it respelt `2147483647`; a
    // directly evaluated script keeps the index as written.
    use tcl_runtime_api::CommandEvaluation::{Compiled, Direct};
    let source = "set r [linsert ${lst} end+2147483647 X]";
    for (release, evaluation, pushed) in [
        ("tcl8.6", Compiled, "2147483647"),
        ("tcl8.6", Direct, "end+2147483647"),
        ("tcl8.5", Compiled, "end+2147483647"),
        ("tcl9.0", Compiled, "end+2147483647"),
    ] {
        let top = crate::compiled::script(release, source, evaluation);
        assert!(
            crate::compiled::has_literal(&top, pushed.as_bytes()),
            "{release}, {evaluation:?}: {:?}",
            top.literals.entries()
        );
    }
}

#[test]
fn a_literal_end_offset_past_int_is_fixed_where_the_release_compiles_it() {
    crate::install_surfaces();
    use tcl_runtime_api::CommandEvaluation::{Compiled, Direct};
    let source = "set r [lrange ${lst} 0 end+2147483647]";
    for (release, evaluation, last) in [
        ("tcl8.6", Compiled, Some(i32::MAX)),
        ("tcl8.6", Direct, None),
        ("tcl8.5", Compiled, None),
    ] {
        let top = crate::compiled::script(release, source, evaluation);
        let range = top
            .instructions
            .iter()
            .find(|instruction| instruction.op == Op::LIST_RANGE_IMM);
        assert_eq!(
            range.map(|instruction| instruction.operands[1].clone()),
            last.map(Operand::Imm),
            "{release}, {evaluation:?}"
        );
    }
}

/// A `::`-qualified head word naming a global builtin compiles as the
/// builtin does: C's compiler finds `::expr` and compiles it with
/// `TclCompileExprCmd`.
#[test]
fn qualified_head_word_compiles_as_the_builtin() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.emit_inline_cmd_subst("[::expr {$x+2}]");
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(
        ops.contains(&Op::ADD),
        "qualified ::expr inlines, got {ops:?}"
    );
    assert!(
        !ops.contains(&Op::INVOKE_STK1),
        "qualified ::expr compiles, got {ops:?}"
    );
}
