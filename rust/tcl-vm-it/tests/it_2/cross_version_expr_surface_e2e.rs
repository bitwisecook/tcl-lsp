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

//! **The `expr` operator set follows the emulated release, however the
//! expression reaches the engine.**
//!
//! `expr` has two entry points, and applying opposite dialect discipline to
//! them is a real hazard. A braced body codegen could specialise compiled to
//! an opcode — `Op::from_binop` is total over `BinOp`, so `**`, `in`/`ni` and
//! the TIP-461 string-ordering operators always get one — and the emulating VM
//! would execute it whatever release it was pretending to be, while the same
//! source reaching the interpreted `exprStk` path is validated against the
//! release's own operator table first and rejected.
//!
//! That split is invisible until the two forms are compared: both return a
//! well-typed value, one of them from an operator the release cannot parse. The
//! vectors below therefore assert two things — the per-release answer, and that
//! the compiled and interpreted spellings of the same expression agree.
//!
//! Introduction releases, verified against the C sources in `tmp/`:
//!
//! | operator | first release | evidence |
//! |---|---|---|
//! | `eq`, `ne` | 8.4 | `tcl8.4.20/generic/tclCompExpr.c:133-134` (`operatorTable`) |
//! | `**` | 8.5 | `tcl8.5.19/generic/tclCompExpr.c:260,416` (`EXPON`, TIP 123); 8.4's table has no `**` and no `EXPON` |
//! | `in`, `ni` | 8.5 | `tcl8.5.19/generic/tclCompExpr.c:264-265,417-418,1896,1917` (`IN_LIST`/`NOT_IN_LIST`, TIP 201) |
//! | `lt`, `le`, `gt`, `ge` | 9.0 | `tcl9.0.4/generic/tclCompExpr.c:273,413,2053` (`STR_LT`, TIP 461); `STR_LT` appears nowhere in 8.6's |
//!
//! The registry's own tables say the same thing and are what the engines read:
//! `BinOp::expr_grammar_min_version` (`rust/tcl-syntax/src/expr/operators.rs`)
//! and `tcl_dialect::EXPR_WORD_OPERATORS`.
//!
//! A vector that expects a rejection prints a fixed word rather than the
//! interpreter's message: the claim under test is *which release* rejects the
//! operator, and the message wording is already pinned by
//! `tcl-vm-it/tests/it_5/expr_surface_e2e.rs` and the registry's own surface tests.

use std::cell::RefCell;
use std::rc::Rc;

use tcl_codegen::codegen::codegen_module;
use tcl_codegen::compile_service::BytecodeCompileService;
use tcl_dialect::TclVersion;
use tcl_lowering::cfg_builder::build_cfg_codegen;
use tcl_lowering::lowering::lower_to_ir_for_bytecode_with_dialect as lower_to_ir;
use tcl_test_support::expressions::{MEMBERSHIP_PRECEDENCE_CASES, MEMBERSHIP_PRECEDENCE_SETUP};

#[derive(Clone, Default)]
struct Capture(Rc<RefCell<Vec<u8>>>);

impl std::io::Write for Capture {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Run `src` in the VM at `version`, returning its `puts` output.
///
/// Compiles *for* the release and then runs at it, exactly as `tclvm` does —
/// the operator gate is a codegen decision, so a dialect-blind compile bakes in
/// the newest grammar's answer and `set_runtime_version` cannot undo it.
fn vm_output(src: &str, version: TclVersion) -> String {
    let dialect = version.dialect_profile_name();
    let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
    let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
    let ir = lower_to_ir(
        src,
        registry.facts(),
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        Some(tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile()),
    );
    let cfg = build_cfg_codegen(&ir, false);
    let asm = codegen_module(&cfg, &ir, registry.facts()).expect("original source namespace");

    let cap = Capture::default();
    let mut vm = tcl_vm::test_support::native_vm_for_release(version, Box::new(cap.clone()));
    vm.set_compiler(Box::new(BytecodeCompileService::for_profile(profile)));
    let _ = vm.run_module(&asm);
    String::from_utf8_lossy(&cap.0.borrow()).trim().to_string()
}

/// One operator and what each release must make of it.
struct Vector {
    name: &'static str,
    /// The expression body, as it appears inside `expr { … }`.
    expr: &'static str,
    /// Tcl 8.4: `eq`/`ne` only.
    want_84: &'static str,
    /// Tcl 8.5 / 8.6: adds `**` (TIP 123) and `in`/`ni` (TIP 201).
    want_8x: &'static str,
    /// Tcl 9.0 / 9.1: adds the string-ordering operators (TIP 461).
    want_90: &'static str,
}

/// What a release that lacks the operator must print.
const REJECTED: &str = "rejected";

const VECTORS: &[Vector] = &[
    Vector {
        name: "eq is in 8.4's operator table",
        expr: "\"a\" eq \"a\"",
        want_84: "1",
        want_8x: "1",
        want_90: "1",
    },
    Vector {
        name: "ne is in 8.4's operator table",
        expr: "\"a\" ne \"a\"",
        want_84: "0",
        want_8x: "0",
        want_90: "0",
    },
    Vector {
        name: "** arrives in 8.5 (TIP 123)",
        expr: "2 ** 3",
        want_84: REJECTED,
        want_8x: "8",
        want_90: "8",
    },
    Vector {
        name: "in arrives in 8.5 (TIP 201)",
        expr: "\"b\" in {a b c}",
        want_84: REJECTED,
        want_8x: "1",
        want_90: "1",
    },
    Vector {
        name: "ni arrives in 8.5 (TIP 201)",
        expr: "\"b\" ni {a b c}",
        want_84: REJECTED,
        want_8x: "0",
        want_90: "0",
    },
    Vector {
        name: "lt arrives in 9.0 (TIP 461)",
        expr: "\"a\" lt \"b\"",
        want_84: REJECTED,
        want_8x: REJECTED,
        want_90: "1",
    },
    Vector {
        name: "le arrives in 9.0 (TIP 461)",
        expr: "\"b\" le \"b\"",
        want_84: REJECTED,
        want_8x: REJECTED,
        want_90: "1",
    },
    Vector {
        name: "gt arrives in 9.0 (TIP 461)",
        expr: "\"a\" gt \"b\"",
        want_84: REJECTED,
        want_8x: REJECTED,
        want_90: "0",
    },
    Vector {
        name: "ge arrives in 9.0 (TIP 461)",
        expr: "\"a\" ge \"b\"",
        want_84: REJECTED,
        want_8x: REJECTED,
        want_90: "0",
    },
];

/// One of the code positions a braced `expr` body reaches codegen through,
/// each with its own re-parse and emission site.
struct Position {
    name: &'static str,
    /// The script, with `@expr@` standing in for the expression body. It
    /// prints the expression's value, or [`REJECTED`] when the release's
    /// `expr` will not take the operator.
    template: &'static str,
    /// Whether the script prints the expression's *truth value* rather than
    /// its value — `if {2 ** 3}` takes 8.5's answer `8` as true.
    boolean: bool,
}

const POSITIONS: &[Position] = &[
    // Value position — `codegen::cmd_subst`'s `[expr {…}]` hook.
    Position {
        name: "value",
        template: "if {[catch {expr {@expr@}} r]} { puts rejected } else { puts $r }\n",
        boolean: false,
    },
    // Catch-body position — `codegen::control_flow`'s catch-body `expr` hook.
    Position {
        name: "catch body",
        template: "set c [catch {expr {@expr@}} r]\nif {$c} { puts rejected } else { puts $r }\n",
        boolean: false,
    },
    // Statement position — the `expr` lowering hook, emitted by
    // `codegen::statements`.
    Position {
        name: "statement",
        template: "if {[catch {set v [expr {@expr@}]} r]} { puts rejected } else { puts $v }\n",
        boolean: false,
    },
    // Condition position — the node the *lowerer* parses, emitted by
    // `codegen::emitter::terminator`.
    Position {
        name: "condition",
        template: "if {[catch {if {@expr@} { set v 1 } else { set v 0 }} r]} { puts rejected } else { puts $v }\n",
        boolean: true,
    },
];

/// The interpreted spelling: the same expression as a *value*, which cannot be
/// specialised at compile time and so goes through `exprStk` and
/// `Vm::eval_expr`.
const INTERPRETED: &str =
    "set e {@expr@}\nif {[catch {expr $e} r]} { puts rejected } else { puts $r }\n";

fn script(template: &str, expr: &str) -> String {
    template.replace("@expr@", expr)
}

/// A value as a [`Position::boolean`] script prints it. Every vector's value is
/// already `0`/`1` or a positive integer, so this is exact rather than a
/// re-implementation of Tcl's truth rule.
fn as_boolean(value: &str) -> &str {
    match value {
        REJECTED | "0" => value,
        _ => "1",
    }
}

#[test]
fn expr_operator_set_follows_the_compiled_release() {
    crate::install_surfaces();
    for v in VECTORS {
        for position in POSITIONS {
            let src = script(position.template, v.expr);
            for (version, value) in [
                (TclVersion::V8_4, v.want_84),
                (TclVersion::V8_5, v.want_8x),
                (TclVersion::V8_6, v.want_8x),
                (TclVersion::V9_0, v.want_90),
                (TclVersion::V9_1, v.want_90),
            ] {
                let want = if position.boolean {
                    as_boolean(value)
                } else {
                    value
                };
                assert_eq!(
                    vm_output(&src, version),
                    want,
                    "[{version:?}] {} ({} position)",
                    v.name,
                    position.name
                );
            }
        }
    }
}

#[test]
fn membership_precedence_matches_c_tcl_in_compiled_and_interpreted_exprs() {
    crate::install_surfaces();
    for version in TclVersion::ALL {
        let oracle = tcl_test_support::witness_tclsh(version);
        for &(expr, expected, _) in MEMBERSHIP_PRECEDENCE_CASES {
            let want = if version == TclVersion::V8_4 {
                REJECTED
            } else {
                expected
            };
            for template in [POSITIONS[0].template, INTERPRETED] {
                let source = format!("{MEMBERSHIP_PRECEDENCE_SETUP}{}", script(template, expr));
                if let Some(oracle) = &oracle {
                    let observed = tcl_test_support::run_script(&oracle.path, source.as_bytes())
                        .expect("C Tcl membership oracle")
                        .strict_text()
                        .expect("clean C Tcl membership result");
                    assert_eq!(observed, want, "C Tcl {version:?}: {source}");
                }
                assert_eq!(
                    vm_output(&source, version),
                    want,
                    "VM {version:?}: {source}"
                );
            }
        }
    }
}

#[test]
fn membership_precedence_matches_jim() {
    crate::install_surfaces();
    let profile = tcl_vm::test_support::profile("jim");
    let mut vm = tcl_vm::test_support::native_vm_for_profile(profile, Box::new(std::io::stdout()));
    vm.set_compiler(Box::new(BytecodeCompileService::for_profile(profile)));
    let oracle = if std::env::var_os("TCL_LSP_REQUIRE_JIM_ORACLE").is_some() {
        Some(tcl_test_support::require_jimsh().expect("required Jim membership oracle"))
    } else {
        tcl_test_support::locate_jimsh().expect("Jim oracle discovery")
    };

    for &(expr, _, want) in MEMBERSHIP_PRECEDENCE_CASES {
        let source = format!("{MEMBERSHIP_PRECEDENCE_SETUP}expr {{{expr}}}");
        if let Some(oracle) = &oracle {
            let script = format!("puts [eval {{{source}}}]\n");
            let observed = tcl_test_support::run_script(&oracle.path, script.as_bytes())
                .expect("Jim membership oracle")
                .strict_text()
                .expect("clean Jim membership result");
            assert_eq!(observed, want, "{source}");
        }
        let completion = vm
            .try_eval_source(&source)
            .expect("Jim membership evaluation");
        assert!(completion.code.is_ok(), "{source}: {completion:?}");
        assert_eq!(
            completion.result.string_bytes().as_ref(),
            want.as_bytes(),
            "{source}"
        );
    }
}

/// A source-identical `expr` must not get two
/// different release disciplines depending only on whether codegen could inline
/// it. The interpreted path has always validated against the release's operator
/// table; this asserts the compiled one reaches the same verdict.
#[test]
fn compiled_and_interpreted_expr_agree_on_every_release() {
    crate::install_surfaces();
    for v in VECTORS {
        let interpreted = script(INTERPRETED, v.expr);
        for position in POSITIONS {
            let compiled = script(position.template, v.expr);
            for version in [
                TclVersion::V8_4,
                TclVersion::V8_5,
                TclVersion::V8_6,
                TclVersion::V9_0,
                TclVersion::V9_1,
            ] {
                let evaluated = vm_output(&interpreted, version);
                let want = if position.boolean {
                    as_boolean(&evaluated)
                } else {
                    &evaluated
                };
                assert_eq!(
                    vm_output(&compiled, version),
                    want,
                    "[{version:?}] {} ({} position vs interpreted)",
                    v.name,
                    position.name
                );
            }
        }
    }
}

/// A constant-folded operator is the sharpest form of the bug: `expr {2 ** 3}`
/// compiled for 8.4 collapsed to a push of `8` before any opcode was chosen, so
/// the release rejected the expression while the compiled script still printed
/// an answer.
#[test]
fn a_pre_floor_operator_is_not_constant_folded() {
    crate::install_surfaces();
    let src = "if {[catch {expr {2 ** 3}} r]} { puts rejected } else { puts $r }\n";
    assert_eq!(vm_output(src, TclVersion::V8_4), REJECTED);
    assert_eq!(vm_output(src, TclVersion::V8_5), "8");
}

/// **The math-function *dispatch mechanism* follows the emulated release too**
/// (#1944).
///
/// The same compiled/interpreted split as the operator vectors above, one layer
/// down. TIP 232 (Tcl 8.5) turned `expr`'s builtin functions into ordinary
/// `tcl::mathfunc::*` commands; Tcl 8.4 has only a fixed C function table and
/// no such command exists, which `tclsh8.4` confirms:
///
/// ```text
/// $ tclsh8.4
/// % set x 4; expr {sqrt($x)}
/// 2.0
/// % llength [info commands ::tcl::mathfunc::*]
/// 0
/// % ::tcl::mathfunc::sqrt 4
/// invalid command name "::tcl::mathfunc::sqrt"
/// ```
///
/// Codegen lowered every `ExprNode::Call` through the command table regardless,
/// so an 8.4 compile of source tclsh8.4 evaluates fine failed with
/// `invalid command name "tcl::mathfunc::sqrt"` while the interpreted spelling
/// — which asks the registry's `RuntimeExprSurface` and reaches 8.4's fixed
/// table — answered `2.0`.
struct FunctionVector {
    name: &'static str,
    /// The expression body, as it appears inside `expr { … }`.
    expr: &'static str,
    /// Tcl 8.4: the fixed pre-TIP-232 function table.
    want_84: &'static str,
    /// Tcl 8.5 and later: the open `tcl::mathfunc::*` command table.
    want_tip232: &'static str,
}

/// Every value is `tclsh` output, read with
/// `set x 4; catch {expr {…}} r; puts $r` on each binary.
const FUNCTION_VECTORS: &[FunctionVector] = &[
    FunctionVector {
        name: "sqrt is in 8.4's fixed function table",
        expr: "sqrt($x)",
        want_84: "2.0",
        want_tip232: "2.0",
    },
    FunctionVector {
        name: "int is in 8.4's fixed function table",
        expr: "int($x)",
        want_84: "4",
        want_tip232: "4",
    },
    FunctionVector {
        name: "a nested call still reaches the fixed table",
        expr: "sqrt($x) + int(2.9)",
        want_84: "4.0",
        want_tip232: "4.0",
    },
    FunctionVector {
        name: "8.4 reports a fixed-table miss as an unknown function",
        expr: "frobnicate($x)",
        want_84: "unknown math function \"frobnicate\"",
        want_tip232: "invalid command name \"tcl::mathfunc::frobnicate\"",
    },
];

/// The compiled spelling: a braced body, which codegen specialises.
const FN_COMPILED: &str = "set x 4\ncatch {expr {@expr@}} r\nputs $r\n";

/// The interpreted spelling: the expression text arrives in a variable, so it
/// can only go through `exprStk` and `Vm::eval_expr`.
const FN_INTERPRETED: &str = "set x 4\nset e {@expr@}\ncatch {expr $e} r\nputs $r\n";

#[test]
fn math_function_dispatch_follows_the_compiled_release() {
    crate::install_surfaces();
    for v in FUNCTION_VECTORS {
        for (version, want) in [
            (TclVersion::V8_4, v.want_84),
            (TclVersion::V8_5, v.want_tip232),
            (TclVersion::V8_6, v.want_tip232),
            (TclVersion::V9_0, v.want_tip232),
            (TclVersion::V9_1, v.want_tip232),
        ] {
            assert_eq!(
                vm_output(&script(FN_COMPILED, v.expr), version),
                want,
                "[{version:?}] {} (compiled)",
                v.name
            );
        }
    }
}

/// The compiled and interpreted spellings must reach the same verdict: the
/// interpreted one already consulted `RuntimeExprSurface`, and #1944 was
/// exactly the two disagreeing under an 8.4 pin.
#[test]
fn compiled_and_interpreted_math_functions_agree_on_every_release() {
    crate::install_surfaces();
    for v in FUNCTION_VECTORS {
        for version in [
            TclVersion::V8_4,
            TclVersion::V8_5,
            TclVersion::V8_6,
            TclVersion::V9_0,
            TclVersion::V9_1,
        ] {
            let interpreted = vm_output(&script(FN_INTERPRETED, v.expr), version);
            assert_eq!(
                vm_output(&script(FN_COMPILED, v.expr), version),
                interpreted,
                "[{version:?}] {} (compiled vs interpreted)",
                v.name
            );
        }
    }
}

/// Byte-compare both spellings against every real `tclsh` on `PATH`, which is
/// what keeps [`FUNCTION_VECTORS`] honest.
#[test]
fn math_function_vectors_match_real_tclsh_when_available() {
    crate::install_surfaces();
    let mut checked = 0usize;
    for version in [
        TclVersion::V8_4,
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        let bin = format!("tclsh{}", version.version_string());
        for v in FUNCTION_VECTORS {
            for template in [FN_COMPILED, FN_INTERPRETED] {
                let src = script(template, v.expr);
                let Some(want) = tclsh_output(&bin, &src) else {
                    continue;
                };
                assert_eq!(
                    vm_output(&src, version),
                    want,
                    "[{version:?}] {} vs real {bin}",
                    v.name
                );
                checked += 1;
            }
        }
    }
    if checked == 0 {
        eprintln!("no system tclsh found — pinned expectations still verified");
    }
}

/// Run `src` under a real tclsh, or `None` when that binary isn't available.
fn tclsh_output(bin: &str, src: &str) -> Option<String> {
    let release = oracle_release(bin).unwrap_or_else(|| panic!("no Tcl release named by {bin}"));
    shared_tclsh_output(release, src)
}

/// The release a `TCLSH86` variable or `tclsh8.6` binary name stands for.
fn oracle_release(name: &str) -> Option<tcl_dialect::TclVersion> {
    let digits: String = name.chars().filter(char::is_ascii_digit).collect();
    tcl_dialect::TclVersion::ALL
        .into_iter()
        .find(|version| version.version_string().replace('.', "") == digits)
}

/// `src` under the shared oracle locator: a missing interpreter is reported,
/// or fails the test when `TCL_LSP_REQUIRE_TCLSH` requires the release.
fn shared_tclsh_output(release: tcl_dialect::TclVersion, src: &str) -> Option<String> {
    let tclsh = tcl_test_support::witness_tclsh(release)?;
    let outcome =
        tcl_test_support::run_script(&tclsh.path, src.as_bytes()).expect("the oracle runs");
    Some(String::from_utf8_lossy(&outcome.stdout).trim().to_owned())
}
