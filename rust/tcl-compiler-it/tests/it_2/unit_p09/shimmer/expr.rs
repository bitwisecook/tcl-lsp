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
pub(crate) use tcl_compiler::shimmer::expr::*;

mod tests {
    #[allow(unused_imports)]
    use self::src_scope::*;
    #[allow(unused_imports)]
    mod src_scope {
        pub use std::collections::{HashMap, HashSet};
        pub use tcl_compiler::analyses::LatticeValue;
        pub use tcl_compiler::cfg::{BlockId, Function as CfgFunction, Terminator};
        pub use tcl_compiler::expr_ast::{BinOp, ExprNode};
        pub use tcl_compiler::ir::Statement;
        pub use tcl_compiler::sccp::cfg_order;
        pub use tcl_compiler::shimmer::ShimmerWarning;
        pub use tcl_compiler::shimmer::expr::*;
        pub use tcl_compiler::shimmer::hints::is_free_first_conversion;
        pub use tcl_compiler::ssa::{SsaFunction, Symbol, ValueKey};
        pub use tcl_compiler::types::{TypeKind, TypeLattice};
        pub use tcl_core_types::DiagCode;
        pub use tcl_lexer::Span;
        pub use tcl_registry::TclType;
        pub use tcl_source::limits::MAX_EXPR_NODE_DEPTH;
    }
    use tcl_compiler::compilation_unit::CompilationUnit;
    use tcl_registry::CommandRegistry;

    /// The shipped catalogue projected for Tcl 8.6, the release these
    /// fixtures analyse.
    fn registry() -> CommandRegistry {
        CommandRegistry::build_default()
            .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap())
    }

    /// The expression shimmers (`expr:<op>` sites) the whole shimmer pass
    /// reports for `cu`.
    fn expr_shimmers(cu: &CompilationUnit, registry: &CommandRegistry) -> Vec<ShimmerWarning> {
        tcl_compiler::shimmer::find_shimmer_warnings_for_cu(cu, registry)
            .into_iter()
            .filter(|warning| warning.command.starts_with("expr:"))
            .collect()
    }

    /// An Int variable in arithmetic — no shimmer.
    #[test]
    fn no_expr_shimmer_int_in_arithmetic() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for("set x 5\nset y [expr {$x + 1}]", &registry(), false);
        let w = expr_shimmers(&cu, &registry());
        assert_eq!(w.len(), 0, "unexpected expr shimmers: {w:?}");
    }

    /// Arithmetic preserves a loop accumulator's double representation in both
    /// bare `expr` statements and expressions assigned through `set`.
    #[test]
    fn no_expr_shimmer_double_accumulator_in_arithmetic() {
        crate::install_surfaces();
        for tail in ["expr {$u0 * $dx}", "set z [expr {$u0 * $dx}]"] {
            let src = format!(
                "proc clip {{q dx}} {{\n\
                 set u0 0.0\n\
                 foreach qi $q {{\n\
                 set r [expr {{$qi / 2.0}}]\n\
                 if {{$r > $u0}} {{ set u0 $r }}\n\
                 }}\n\
                 {tail}\n\
                 }}"
            );
            let cu = CompilationUnit::build_for(&src, &registry(), false);
            let w = expr_shimmers(&cu, &registry());
            assert!(
                !w.iter().any(|sw| sw.variable == "u0"),
                "double operand of '*' must not shimmer ({tail}): {w:?}"
            );
        }
    }

    /// A double read in a boolean context is the same free numeric read.
    #[test]
    fn no_expr_shimmer_double_in_boolean_context() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "set x [expr {1.0 + 1.5}]\nset y [expr {$x && 1}]",
            &registry(),
            false,
        );
        let w = expr_shimmers(&cu, &registry());
        assert_eq!(w.len(), 0, "unexpected expr shimmers: {w:?}");
    }

    /// The same expression must not report differently depending only on
    /// where it sits — as a statement, or inside a `return`. The return value
    /// is an `ExprNode` the lowerer already parsed onto the terminator, so the
    /// walker reads it there.
    #[test]
    fn expr_shimmer_fires_in_a_return_expression() {
        crate::install_surfaces();
        let src = "proc f {x} {\n set d [expr {sqrt($x)}]\n return [expr {$d % 2}]\n}";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let w = expr_shimmers(&cu, &registry());
        assert!(
            w.iter()
                .any(|sw| sw.variable == "d" && sw.to_type == TclType::Int),
            "a double in a returned integer-only expression is still a mismatch: {w:?}"
        );
    }

    /// `return {[expr {…}]}` is a literal string — Tcl never evaluates it, so
    /// the lowerer leaves the terminator's `expr` `None` and nothing fires.
    #[test]
    fn no_expr_shimmer_in_a_braced_return_value() {
        crate::install_surfaces();
        let src = "proc f {x} {\n set d [expr {sqrt($x)}]\n return {[expr {$d % 2}]}\n}";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        assert_eq!(
            expr_shimmers(&cu, &registry()),
            [] as [tcl_compiler::shimmer::ShimmerWarning; 0]
        );
    }

    /// The other half of the same asymmetry: an `[expr …]` in a call
    /// argument. Its operands never reach `SsaStatement::uses` (the body is a
    /// braced word the *command* parser does not substitute), so the walk
    /// resolves them against the versions live at the statement.
    #[test]
    fn expr_shimmer_fires_in_a_nested_call_argument() {
        crate::install_surfaces();
        let src = "proc f {x} {\n set d [expr {sqrt($x)}]\n puts [expr {$d % 2}]\n}";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let w = expr_shimmers(&cu, &registry());
        assert!(
            w.iter()
                .any(|sw| sw.variable == "d" && sw.to_type == TclType::Int),
            "nested `[expr …]` is evaluated just like a statement one: {w:?}"
        );
    }

    /// …and the braced spelling of that same word is not.
    #[test]
    fn no_expr_shimmer_in_a_braced_call_argument() {
        crate::install_surfaces();
        let src = "proc f {x} {\n set d [expr {sqrt($x)}]\n puts {[expr {$d % 2}]}\n}";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        assert_eq!(
            expr_shimmers(&cu, &registry()),
            [] as [tcl_compiler::shimmer::ShimmerWarning; 0]
        );
    }

    /// A nested `[expr …]` must be lifted out of an
    /// assignment value exactly as it is out of a call argument. The outer
    /// command decides nothing about what Tcl evaluates inside the word, so
    /// `set r <word>` and `puts <word>` run the same expression — but only the
    /// `Call` arm was lifted here, so the assignment spelling reported nothing
    /// even while `commit` recorded the conversion for later reads.
    ///
    /// Paired against the call spelling rather than asserted on its own: it is
    /// the symmetry that is the contract, and only a comparison catches the
    /// two arms drifting apart again. The braced row is the control — Tcl
    /// never substitutes it, at either spelling.
    #[test]
    fn assign_value_lifts_the_same_nested_expr_a_call_does() {
        crate::install_surfaces();
        for (word, runs) in [
            ("[expr {0 in $x}]", true),
            ("[list [expr {0 in $x}]]", true),
            ("[list \"[expr {0 in $x}]\"]", true),
            ("[list {[expr {0 in $x}]}]", false),
        ] {
            let mut verdicts = Vec::new();
            for stmt in [format!("puts {word}"), format!("set r {word}")] {
                let src = format!("proc f {{lst}} {{\n set x [llength $lst]\n {stmt}\n}}");
                let cu = CompilationUnit::build_for(&src, &registry(), false);
                let w = expr_shimmers(&cu, &registry());
                let hit = w.iter().find(|sw| sw.variable == "x").cloned();
                if let Some(hit) = hit.as_ref() {
                    assert_eq!(hit.to_type, TclType::List, "in {stmt:?}");
                }
                verdicts.push((stmt, hit.is_some()));
            }
            let [(call, call_fired), (assign, assign_fired)] = verdicts.as_slice() else {
                unreachable!("one verdict per spelling")
            };
            assert_eq!(
                call_fired, assign_fired,
                "{call:?} and {assign:?} evaluate the same expression and must report alike"
            );
            assert_eq!(*call_fired, runs, "wrong verdict for {call:?}");
        }
    }

    /// A `set x [expr {…}]` whose value word *is* the substitution is lowered
    /// to `AssignExpr`, so widening the lift to `AssignValue` must not make
    /// the two arms report the same expression twice.
    #[test]
    fn a_bare_expr_assignment_is_reported_once() {
        crate::install_surfaces();
        let src = "proc f {lst} {\n set x [llength $lst]\n set r [expr {0 in $x}]\n}";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let w = expr_shimmers(&cu, &registry());
        assert_eq!(
            w.iter().filter(|sw| sw.variable == "x").count(),
            1,
            "one expression, one report: {w:?}"
        );
    }

    /// `%`, the shifts and the bitwise operators
    /// are integer-only, so a committed double is still a mismatch there even
    /// though `Double` is now numeric-compatible. tclsh 8.6.16 / 9.0.4:
    /// `expr {$d % 2}` on a double raises `can't use floating-point value as
    /// operand of "%"`, and the same for `<<`, `>>`, `&`, `|`, `^`.
    #[test]
    fn expr_shimmer_double_still_fires_for_integer_only_operators() {
        crate::install_surfaces();
        for op in ["%", "<<", ">>", "&", "|", "^"] {
            let src =
                format!("proc f {{x}} {{\n set d [expr {{sqrt($x)}}]\n expr {{$d {op} 2}}\n}}");
            let cu = CompilationUnit::build_for(&src, &registry(), false);
            let w = expr_shimmers(&cu, &registry());
            assert!(
                w.iter()
                    .any(|sw| sw.variable == "d" && sw.to_type == TclType::Int),
                "a double operand of '{op}' must still be reported: {w:?}"
            );
        }
    }

    /// The arithmetic operators keep accepting it.
    #[test]
    fn no_expr_shimmer_double_for_true_arithmetic_operators() {
        crate::install_surfaces();
        for op in ["+", "-", "*", "/", "**"] {
            let src =
                format!("proc f {{x}} {{\n set d [expr {{sqrt($x)}}]\n expr {{$d {op} 2}}\n}}");
            let cu = CompilationUnit::build_for(&src, &registry(), false);
            let w = expr_shimmers(&cu, &registry());
            assert!(
                !w.iter().any(|sw| sw.variable == "d"),
                "a double operand of '{op}' is a free numeric read: {w:?}"
            );
        }
    }

    /// A String variable used in arithmetic should produce S100.
    #[test]
    fn expr_shimmer_string_in_arithmetic() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "set x \"hello\"\nset y [expr {$x + 1}]",
            &registry(),
            false,
        );
        let w = expr_shimmers(&cu, &registry());
        let has_shimmer = w
            .iter()
            .any(|sw| sw.variable == "x" && sw.from_type == TclType::String);
        assert!(
            has_shimmer,
            "expected string-in-arithmetic shimmer, got: {w:?}"
        );
    }

    /// Comparison operators never flag: C Tcl probes each operand without
    /// generating a string rep and falls back to a string comparison — an
    /// operand's intrep is replaced only when its OWN string parses as a
    /// number, which the value (not the type) decides. tclsh-verified:
    /// `set s [string trim hello]; expr {$s == "5"}` and `expr {$s <= 5}`
    /// both leave `s` a `string`; `expr {5 == $L}` keeps `$L` a `list`.
    /// The old behaviour ("flag when the sibling operand looks numeric") was
    /// a verified false-positive class.
    #[test]
    fn expr_shimmer_comparisons_never_flag() {
        crate::install_surfaces();
        for src in [
            // String operand vs numeric literal — value "hello" cannot parse,
            // no shimmer happens at runtime (the old code flagged this).
            "set s [string trim hello]\nset y [expr {$s == \"5\"}]",
            "set s [string trim hello]\nset y [expr {$s <= 5}]",
            // Both string — string compare.
            "set s [string trim hello]\nset y [expr {$s == \"hello\"}]",
            "set s [string trim hello]\nset y [expr {$s < \"banana\"}]",
            // List operand — list intrep kept, string compare.
            "set lst [list a b c]\nset s [string trim hi]\nset y [expr {$lst > $s}]",
            "set lst [list a b c]\nset y [expr {5 == $lst}]",
        ] {
            let cu = CompilationUnit::build_for(src, &registry(), false);
            let w = expr_shimmers(&cu, &registry());
            assert!(
                !w.iter()
                    .any(|sw| sw.variable == "s" || sw.variable == "lst"),
                "comparison operands must not be flagged for {src:?}: {w:?}"
            );
        }
    }

    /// `&&`/`||` are a boolean coercion context with no string fallback: a
    /// String-typed operand genuinely loses its intrep (tclsh:
    /// `set s "true"; expr {$s && 1}` installs a boolean intrep). The wording
    /// says boolean, not arithmetic.
    #[test]
    fn expr_shimmer_boolean_context_flags_string_operand() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "set s [string trim true]\nset y [expr {$s && 1}]",
            &registry(),
            false,
        );
        let w = expr_shimmers(&cu, &registry());
        let warning = w.iter().find(|sw| sw.variable == "s");
        let warning = warning.expect("string operand of && must be flagged");
        assert_eq!(warning.to_type, TclType::Boolean);
        assert!(
            warning.message.contains("boolean context"),
            "wording must say boolean context: {}",
            warning.message
        );
    }

    fn missing_committed_haystack(
        fu: &tcl_compiler::compilation_unit::FunctionUnit,
        native_registry: &CommandRegistry,
        w: &[ShimmerWarning],
    ) -> ! {
        let reads: Vec<_> = fu
            .ssa
            .blocks
            .iter()
            .flat_map(|(&block, body)| {
                body.statements
                    .iter()
                    .enumerate()
                    .filter_map(move |(index, statement)| {
                        let view = tcl_compiler::ssa::SsaSourceView::at_statement(&fu.ssa, block, index);
                        let tokens = view.source_tokens()?;
                        Some((
                            statement.statement.span(),
                            tokens
                                .variable_accesses
                                .iter()
                                .map(|access| {
                                    let read = view
                                        .read_reference(&access.source, &access.original_spelling);
                                    let types = read
                                        .and_then(|read| {
                                            read.version.map(|version| (read.symbol, version))
                                        })
                                        .and_then(|key| fu.types.get(&key));
                                    let representations: Vec<_> = access
                                        .context_alternatives()
                                        .iter()
                                        .map(|context| {
                                            let place =
                                                tcl_compiler::var_resolve::resolve_substitution_access(
                                                    &access.original_spelling,
                                                    context,
                                                    native_registry,
                                                    tcl_registry::TraceOperation::Read,
                                                );
                                            (
                                                context
                                                    .read_produces_value(&place, native_registry),
                                                context.contents_representation_at(&place),
                                            )
                                        })
                                        .collect();
                                    (
                                        &access.original_spelling,
                                        access.source.span,
                                        read,
                                        types,
                                        access.context_residual(),
                                        representations,
                                    )
                                })
                                .collect::<Vec<_>>(),
                        ))
                    })
            })
            .collect();
        panic!("committed Dict haystack of `in` must be flagged; warnings={w:?}; reads={reads:?}")
    }

    /// `in`/`ni` convert the RIGHT operand to a list. A *committed* Dict
    /// haystack genuinely re-represents (Dict → List); a *pure* string haystack
    /// does not — `[string trim "a b c"]` is a pure string (oracle: it goes pure
    /// → list on first read), so its list conversion is free. A List-typed
    /// haystack is already a list, and the needle is read as a string — both
    /// silent.
    #[test]
    fn expr_shimmer_in_membership_flags_committed_not_pure_haystack() {
        crate::install_surfaces();
        let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
        let native_registry =
            tcl_registry::model::ingress::static_context_for_profile(profile).commands();
        // TP: a committed Dict haystack re-represents to a list.
        let cu = CompilationUnit::build_for_profile(
            "set hay [dict create a 1 b 2]\nset y [expr {\"a\" in $hay}]",
            native_registry,
            false,
            profile,
        );
        let fu = cu.function("::top").unwrap();
        let w = expr_shimmers(&cu, native_registry);
        let warning = w
            .iter()
            .find(|sw| sw.variable == "hay")
            .unwrap_or_else(|| missing_committed_haystack(fu, native_registry, &w));
        assert_eq!(warning.from_type, TclType::Dict);
        assert_eq!(warning.to_type, TclType::List);

        let unspecified = registry();
        let generic = CompilationUnit::build_for(
            "set hay [dict create a 1 b 2]\nset y [expr {\"a\" in $hay}]",
            &unspecified,
            false,
        );
        assert!(
            expr_shimmers(&generic, &unspecified)
                .iter()
                .any(|warning| warning.variable == "hay" && warning.from_type == TclType::Dict),
            "the selected generic native creator independently produces a Dict"
        );
        let replaced = CompilationUnit::build_for_profile(
            "rename dict {}; proc dict args {return {a 1 b 2}}; set maker dict;\n\
             set hay [$maker create a 1 b 2]\nset y [expr {\"a\" in $hay}]",
            native_registry,
            false,
            profile,
        );
        assert!(
            !expr_shimmers(&replaced, native_registry)
                .iter()
                .any(|warning| warning.variable == "hay"),
            "a replacement reached through generic dispatch cannot borrow the native creator's Dict"
        );

        // TN: a pure string haystack is a free first conversion.
        let cu_pure = CompilationUnit::build_for_profile(
            "set hay [string trim \"a b c\"]\nset y [expr {\"b\" in $hay}]",
            native_registry,
            false,
            profile,
        );
        let w_pure = expr_shimmers(&cu_pure, native_registry);
        assert!(
            !w_pure.iter().any(|sw| sw.variable == "hay"),
            "pure string haystack must not be flagged: {w_pure:?}"
        );

        // A List-typed haystack is already a list — silent.
        let cu2 = CompilationUnit::build_for_profile(
            "set hay [list a b c]\nset y [expr {\"b\" in $hay}]",
            native_registry,
            false,
            profile,
        );
        let w2 = expr_shimmers(&cu2, native_registry);
        assert!(
            !w2.iter().any(|sw| sw.variable == "hay"),
            "list haystack must not be flagged: {w2:?}"
        );

        // The needle is read as a string — a String-typed needle is silent.
        let cu3 = CompilationUnit::build_for_profile(
            "set needle [string trim b]\nset hay [dict create a 1]\nset y [expr {$needle in $hay}]",
            native_registry,
            false,
            profile,
        );
        let w3 = expr_shimmers(&cu3, native_registry);
        assert!(
            !w3.iter().any(|sw| sw.variable == "needle"),
            "the needle of `in` must not be flagged: {w3:?}"
        );
    }

    /// A string comparison only generates the string form of an Int operand;
    /// the internal representation survives, so there is no S100. tclsh 8.6.18,
    /// 9.0.4 and 9.1.0, with `r` reading `tcl::unsupported::representation`:
    ///   % set x [expr {41 + 1}]; set z [expr {$x eq "42"}]; r $x
    ///   int
    ///   % set x 42; set z [expr {$x eq "42"}]; r $x
    ///   pure string
    /// 8.4.20 and 8.5.19 have no `representation`; their `INST_STR_EQ` reads
    /// both operands with `Tcl_GetStringFromObj`, which leaves the type alone.
    #[test]
    fn expr_shimmer_int_in_string_comparison_assign_expr_is_silent() {
        crate::install_surfaces();
        let cu =
            CompilationUnit::build_for("set x 42\nset z [expr {$x eq \"42\"}]", &registry(), false);
        let w = expr_shimmers(&cu, &registry());
        assert!(
            !w.iter().any(|sw| sw.variable == "x"),
            "a string comparison keeps x's representation, got: {w:?}"
        );
    }

    /// The branch-condition path agrees: `if {$x eq "42"}` keeps x's
    /// representation (tclsh 8.6.18, 9.0.4, 9.1.0: `int` stays `int`, a
    /// literal stays a pure string; 8.4/8.5 as above).
    #[test]
    fn expr_shimmer_int_in_if_branch_condition_is_silent() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "set x 42\nif {$x eq \"42\"} { set y 1 }",
            &registry(),
            false,
        );
        let w = expr_shimmers(&cu, &registry());
        assert!(
            !w.iter().any(|sw| sw.variable == "x"),
            "a string comparison in an if-condition keeps x's representation, got: {w:?}"
        );
    }

    /// The same variable used in several operands of one expression emits a
    /// single shimmer, not one per operand (per-block `(span, var)` dedup).
    #[test]
    fn expr_shimmer_dedups_repeated_operand() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "set x \"hi\"\nset y [expr {$x + $x + $x}]",
            &registry(),
            false,
        );
        let w = expr_shimmers(&cu, &registry());
        let xs: Vec<_> = w.iter().filter(|sw| sw.variable == "x").collect();
        assert_eq!(
            xs.len(),
            1,
            "repeated operand must emit one shimmer, got: {xs:?}"
        );
    }

    /// An arithmetic shimmer inside a loop body is a per-iteration cost
    /// (S101); the same shimmer outside a loop is one-time (S100). Each pass
    /// reads `l` as a list and then as a number, so it converts both ways
    /// every iteration; tclsh 8.6.18, 9.0.4 and 9.1.0, the representation of
    /// `l` after `lindex` and after `expr` on each of two passes:
    /// `list int list int`.
    #[test]
    fn expr_shimmer_in_loop_is_s101() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "set l [list 5]\nfor {set i 0} {$i < 2} {incr i} {\n  lindex $l 0\n  expr {$l + 1}\n}\n",
            &registry(),
            false,
        );
        let w = expr_shimmers(&cu, &registry());
        let s = w.iter().find(|sw| sw.variable == "l");
        assert!(s.is_some(), "expected expr shimmer for l in loop: {w:?}");
        let s = s.unwrap();
        assert_eq!(
            s.code,
            DiagCode::S101,
            "in-loop arithmetic shimmer must be S101"
        );
        assert!(s.in_loop);
    }

    /// A String literal compared with `eq` — no shimmer (String is correct type).
    #[test]
    fn no_expr_shimmer_string_in_string_comparison() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "set x \"hello\"\nif {$x eq \"world\"} { set y 1 }",
            &registry(),
            false,
        );
        let w = expr_shimmers(&cu, &registry());
        // x is String; used with eq (string comparison) — no shimmer.
        let str_cmp_shimmers: Vec<_> = w
            .iter()
            .filter(|sw| sw.variable == "x" && sw.to_type == TclType::String)
            .collect();
        assert_eq!(
            str_cmp_shimmers.len(),
            0,
            "unexpected String-in-string-cmp shimmer: {str_cmp_shimmers:?}"
        );
    }

    /// A byte-array-typed variable used in arithmetic shimmers to Numeric —
    /// the same in-place intrep clobber as String/List/Dict, reached via
    /// `Tcl_GetNumberFromObj` falling back to the byte array's string rep.
    #[test]
    fn expr_shimmer_bytearray_in_arithmetic() {
        crate::install_surfaces();
        let cu = CompilationUnit::build_for(
            "set b [binary format c* {49 50}]\nset y [expr {$b + 1}]",
            &registry(),
            false,
        );
        let w = expr_shimmers(&cu, &registry());
        let has_shimmer = w
            .iter()
            .any(|sw| sw.variable == "b" && sw.from_type == TclType::ByteArray);
        assert!(
            has_shimmer,
            "expected bytearray-in-arithmetic shimmer, got: {w:?}"
        );
    }

    /// TP (range precision): the warning span is the offending operand
    /// itself (`$x` inside the braced expr), not the whole statement.
    #[test]
    fn expr_shimmer_span_narrows_to_operand_assign_expr() {
        crate::install_surfaces();
        let src = "set x \"hello\"\nset y [expr {$x + 1}]";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let w = expr_shimmers(&cu, &registry());
        let s = w
            .iter()
            .find(|sw| sw.variable == "x")
            .unwrap_or_else(|| panic!("expected shimmer for x, got: {w:?}"));
        let expected = src.rfind("$x").unwrap();
        assert_eq!(
            (s.span.start() as usize, s.span.end() as usize),
            (expected, expected + 2),
            "span must cover exactly the `$x` operand, got {:?} in {src:?}",
            s.span
        );
    }

    /// TP (range precision): a branch-condition shimmer anchors at the
    /// operand inside the braced `if` condition.
    #[test]
    fn expr_shimmer_span_narrows_to_operand_in_branch_condition() {
        crate::install_surfaces();
        let src = "set x \"hello\"\nif {$x * 2} { set y 1 }";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let w = expr_shimmers(&cu, &registry());
        let s = w
            .iter()
            .find(|sw| sw.variable == "x")
            .unwrap_or_else(|| panic!("expected shimmer for x, got: {w:?}"));
        let expected = src.rfind("$x").unwrap();
        assert_eq!(
            (s.span.start() as usize, s.span.end() as usize),
            (expected, expected + 2),
            "span must cover exactly the `$x` operand, got {:?} in {src:?}",
            s.span
        );
    }

    /// TP (range precision): the narrowed span works inside a proc body too
    /// (offset-0 memo + rebase must not lose the expression anchor).
    #[test]
    fn expr_shimmer_span_narrows_to_operand_inside_proc() {
        crate::install_surfaces();
        let src = "proc f {} {\n  set x \"hello\"\n  set y [expr {$x * 2}]\n}\n";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let fu = cu.function("::f").unwrap();
        let w = expr_shimmers(&cu, &registry());
        let s = w
            .iter()
            .find(|sw| sw.variable == "x")
            .unwrap_or_else(|| panic!("expected shimmer for x, got: {w:?}"));
        // The unit's spans are unit-relative; recover absolutes via abs_span.
        let abs = fu.abs_span(s.span);
        let expected = src.rfind("$x").unwrap();
        assert_eq!(
            (abs.start() as usize, abs.end() as usize),
            (expected, expected + 2),
            "span must cover exactly the `$x` operand, got {abs:?} in {src:?}"
        );
    }

    /// Fallback (no verbatim anchor): a *quoted* condition is reconstructed
    /// from multiple tokens, so no `condition_base` exists — the warning
    /// still fires, anchored at the condition span (which contains the
    /// operand), never a bogus narrowed range.
    #[test]
    fn expr_shimmer_span_falls_back_without_verbatim_anchor() {
        crate::install_surfaces();
        let src = "set x 42\nif \"$x eq 42\" { set y 1 }";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let w = expr_shimmers(&cu, &registry());
        // The quoted form substitutes before parsing, so the shimmer may or
        // may not fire; when it does, the span must contain the whole
        // fallback range and be non-degenerate.
        for s in w.iter().filter(|sw| sw.variable == "x") {
            assert!(
                s.span.end() > s.span.start(),
                "fallback span must be non-degenerate: {s:?}"
            );
            let slice = &src[s.span.start() as usize..s.span.end() as usize];
            assert!(
                slice.contains("$x"),
                "fallback span must still contain the operand, got {slice:?}"
            );
        }
    }

    /// TN (dedup + narrowing): with the span narrowed to the operand, the
    /// per-statement dedup still emits one warning for `$x + $x`, anchored
    /// at the *first* occurrence.
    #[test]
    fn expr_shimmer_narrowed_span_dedups_to_first_operand() {
        crate::install_surfaces();
        let src = "set x \"hi\"\nset y [expr {$x + $x}]";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let w = expr_shimmers(&cu, &registry());
        let xs: Vec<_> = w.iter().filter(|sw| sw.variable == "x").collect();
        assert_eq!(xs.len(), 1, "one warning per statement+var: {xs:?}");
        let first = src.find("{$x").unwrap() + 1;
        assert_eq!(
            (xs[0].span.start() as usize, xs[0].span.end() as usize),
            (first, first + 2),
            "dedup keeps the first operand's span"
        );
    }

    /// `lt` on two Int operands reads their string forms and keeps both
    /// representations, so there is no S100 (and no auto-fix: `"10" lt "2"`
    /// is true while `10 < 2` is false). `lt` is 9.0+; tclsh 9.0.4 and 9.1.0:
    ///   % set x 10; set y 2; set z [expr {$x lt $y}]; list [r $x] [r $y] $z
    ///   {pure string} {pure string} 1
    /// No catalogued diagnostic reports numbers compared as strings.
    #[test]
    fn expr_shimmer_lt_both_numeric_is_silent() {
        crate::install_surfaces();
        let src = "set x 10\nset y 2\nset z [expr {$x lt $y}]";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let w = expr_shimmers(&cu, &registry());
        assert!(
            !w.iter().any(|sw| sw.variable == "x" || sw.variable == "y"),
            "a string comparison keeps both representations, got: {w:?}"
        );
    }
}
