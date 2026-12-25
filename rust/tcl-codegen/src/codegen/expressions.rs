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

//! Expression AST compilation to bytecode.
//!
//! Extends [`CodegenCtx`] with [`CodegenCtx::emit_expr`] which walks an
//! [`ExprNode`] tree and produces the corresponding bytecode
//! instructions.

use tcl_registry::expr_surface::{MathFunctionCallTarget, RuntimeExprSurface};

use super::{CodegenCtx, Op, Operand, bytecode_imm};
use tcl_expr::ast::{BinOp, ExprNode, render_expr};
use tcl_source::limits::MAX_EXPR_NODE_DEPTH;
use tcl_values::expr::{Env, FoldPolicy, TclValue, eval_tcl_expr_with_math_bindings};

/// Whether `text` begins the way a numeral does — an optional sign then an
/// ASCII digit — which is what makes a failed parse a *bad number* rather than
/// simply a non-numeric word. C draws the same line in `ParseLexeme`: a word
/// starting with a digit is scanned as a NUMBER and diagnosed if it does not
/// parse, while a word starting with a letter is a bareword (a function name,
/// or an error) and never a numeral diagnosis.
fn starts_like_a_numeral(text: &str) -> bool {
    let bytes = text.as_bytes();
    let rest = match bytes.first() {
        Some(b'+' | b'-') => &bytes[1..],
        _ => bytes,
    };
    rest.first().is_some_and(u8::is_ascii_digit)
}

impl CodegenCtx<'_> {
    /// Read a Tcl source word as a wide integer under this module's compile
    /// target, for an operand baked into the bytecode at compile time.
    ///
    /// `str::parse::<i64>` is wrong here even though it looks harmless: it is
    /// Rust's decimal grammar, not Tcl's, so it reads `010` as 10 on every
    /// release (8.6 says 8), rejects `0x10`/`0o17`/`1_0` that Tcl accepts, and
    /// accepts nothing Tcl's radix forms need. An operand folded into an
    /// instruction has to mean what the target release says it means.
    pub(super) fn parse_int_operand(&self, text: &str) -> Option<i64> {
        let flags = tcl_syntax::number::ParseFlags {
            integer_only: true,
            ..tcl_syntax::number::ParseFlags::for_syntax(self.numbers)
        };
        match tcl_syntax::number::parse_whole_with(text, flags)? {
            tcl_syntax::number::Number::Int(v) => Some(v),
            _ => None,
        }
    }

    /// The constant-folding policy for this module's compile target.
    ///
    /// The registry answers the iRules-operator and character-model facts, but
    /// its *numeric* answers are re-derived from whatever profile it happens to
    /// carry — and a hand-built registry has none, so `octal_fold_policy` falls
    /// back to a loaded-packs heuristic that reads a 9.0 target as 8.x octal.
    /// `CodegenCtx::numbers` comes from `Module.dialect`, which is the compile
    /// target itself, so it wins.
    ///
    /// Two sources for one fact is exactly the drift the single number facility
    /// exists to prevent: before this, `puts "x: [expr {0755 + 1}]"` folded to
    /// 494 for a 9.0 target while the bare `puts [expr {0755 + 1}]` gave the
    /// correct 756, because only one of the two paths reached a profile-built
    /// registry.
    pub(super) fn fold_policy(&self) -> FoldPolicy {
        let selected = self.dialect.map_or_else(
            || FoldPolicy::from_registry(self.registry),
            |profile| {
                FoldPolicy::for_profile(Some(self.numbers.leading_zero_is_octal()), Some(profile))
                    .with_invocation_dialect(tcl_native_model::InvocationDialect::of_profile(
                        profile,
                    ))
            },
        );
        let selected = self
            .invocation_dialect
            .map_or(selected, |native| selected.with_invocation_dialect(native));
        FoldPolicy {
            octal: Some(self.numbers.leading_zero_is_octal()),
            numbers: Some(self.numbers),
            ..selected
        }
    }

    /// Compile an expression AST node; leaves the result on TOS.
    ///
    /// Returns `true` when the result is *guaranteed numeric*
    /// (arithmetic, comparison, logical, bitwise, or literal number),
    /// `false` when it might be a string (variable, ternary, function
    /// call, command subst).
    ///
    /// `tryCvtToNumeric` is **never** emitted by this method — the
    /// caller is responsible for emitting it when the return value is
    /// Emit a `Literal` expression — falls back to exprStk for
    /// invalid prefix literals (`0o289`, `0xGG`) so the runtime
    /// reports the parse error.  Returns `true` (numeric coercion
    /// guaranteed by Tcl literal handling).
    fn emit_expr_literal(&mut self, text: &str) -> bool {
        // What the *target release* decides here is whether the text is a
        // numeral at all — not what it evaluates to. `0o8` is never one, `0d99`
        // is one only from 9.0, `0o17` only from 8.5. Everything about the
        // spelling that is release-dependent (is `0755` octal 493 or decimal
        // 755?) is settled later, by the `tryCvtToNumeric` the caller emits,
        // running in a runtime built for this same dialect.
        //
        // A valid numeral is *not* folded, because C does not fold one:
        //
        //     % tcl::unsupported::disassemble script {expr {0xFF}}
        //     (0) push1 0    # "0xFF"
        //     (2) tryCvtToNumeric
        //
        // `CompileExprTree`'s `OT_LITERAL` case pushes the source spelling and
        // leaves `convert` set, so the root emits `INST_TRY_CVT_TO_NUMERIC`.
        // Only a *compound* constant subtree folds (`expr {1+1}` pushes `"2"`
        // and clears `convert`, via `ExecConstantExprTree`) — that path is
        // `tcl_expr_eval`'s, and it is dialect-aware in its own right. Folding
        // here instead would put the value where C puts the spelling: the same
        // answer, a different literal pool and one instruction fewer.
        let trimmed = text.trim();
        if tcl_syntax::number::is_whole_number(trimmed, self.numbers) {
            let policy = self.fold_policy();
            let evaluates_literal_separately = policy
                .arithmetic
                .is_some_and(|policy| !policy.normalizes_expression_result());
            let fixed_width_overflow = policy.arithmetic
                == Some(tcl_dialect::NativeArithmetic::Tcl84Wide)
                && tcl_syntax::number::parse_whole_with(
                    trimmed,
                    tcl_syntax::number::ParseFlags::for_syntax(self.numbers),
                )
                .is_some_and(|number| {
                    tcl_syntax::expr::wide::parsed_literal(
                        tcl_dialect::NativeArithmetic::Tcl84Wide,
                        &number,
                    ) == Err(tcl_syntax::expr::wide::WideError::LiteralOverflow)
                });
            if evaluates_literal_separately || fixed_width_overflow {
                // Native literal conversion and final string normalization are
                // separate operations. Re-enter the shared expression evaluator
                // for this exact literal; no command lookup or substitution is
                // introduced by its already-proved numeral spelling.
                self.push_lit(trimmed);
                self.emit(Op::EXPR_STK, vec![]);
                return true;
            }
            self.push_lit(trimmed);
            // Not canonical: the caller emits `tryCvtToNumeric`, which converts
            // under the runtime's grammar (`1e3` → `1000.0`, `0xFF` → `255`).
            return false;
        }
        // A numeral this release cannot read — `0o8` anywhere, `0d99`/`1_0`/`08`
        // before 9.0. C classifies it as a bareword and compiles a syntax error;
        // `exprStk` raises the same diagnosis at run time with the full
        // `ParseExpr` message.
        //
        // Only for text that *tries* to be a numeral, i.e. starts with a digit
        // after an optional sign. `Literal` is not exclusively an expression
        // operand: `cfg_lower` models an exact-`switch` arm pattern as one so
        // the `STR_EQ(subject, pattern)` condition stays foldable into a jump
        // table, and those patterns are arbitrary strings. Diverting every
        // non-numeral here would compile `switch zz { a {…} }` into an `expr`
        // evaluation of the bareword `a`.
        if starts_like_a_numeral(trimmed) {
            self.push_lit(text);
            self.emit(Op::EXPR_STK, vec![]);
            return true;
        }
        self.push_lit(text);
        false
    }

    /// Emit a `String` expression — strips surrounding `"..."` or
    /// `{...}` delimiters and processes backslash escapes.  Returns
    /// `false` (string isn't necessarily numeric).
    fn emit_expr_string(&mut self, text: &str) -> bool {
        // A whole braced operand `{…}` is a literal — no substitution, which is
        // both halves of this arm.
        //
        // *Whole*, through the shared owner, because `{` first and `}` last is
        // only the necessary condition: `{}${z}` closes its leading brace at
        // byte 1, and stripping it yields the unbalanced `}${z}`, on which the
        // VM raises `missing close-brace for variable name` — so
        // `switch -- "{}$z" …` (whose subject reaches codegen as an
        // `ExprNode::String` operand) would refuse a script both oracles run.
        //
        // *Verbatim*, because the content of a braced word is its finished
        // value: pushed substituting, `expr {{a[nope]}}` runs `nope` where both
        // oracles answer with the literal `a[nope]`. This is the brace-word
        // entry point (`push_lit_verbatim`), not the plain-value one, because
        // here the word really is braced and the `\<newline>` continuation
        // collapse really is its rule.
        if let Some(inner) = tcl_syntax::word_rules::whole_braced_word(text) {
            self.push_lit_verbatim(inner);
            return false;
        }
        // A quote-delimited operand `"…"` is a double-quoted word: its `$var` /
        // `[cmd]` / backslash escapes are substituted, so `expr {"item $i"}` is
        // `"item 0"`, not the literal `item $i` (append-5.1, the `$x eq "…$y"`
        // idiom). Decompose it into literal / variable / command parts (the expr
        // text is not pre-normalised to `${name}`, so go through the template
        // parser, which handles bare `$var`) and concat them.
        if let Some(inner) = tcl_syntax::expr::quoted_string_body(text) {
            // No `$`/`[`: a pure literal. Decode with the *full* backslash decoder
            // (`\xNN`, `\NNN`, `\uNNNN`, …), which the template parser's simplified
            // literal decoding does not cover (expr-8.13's `"\374"`).
            if !inner.contains('$') && !inner.contains('[') {
                // Decoded here, so this is the operand's finished value and
                // must not be read back as source: `expr {"{abc}"}` answered
                // `abc` because the value `{abc}` was pushed substituting and
                // the VM took it for a braced literal.
                self.push_decoded_literal(inner);
                return false;
            }
            match tcl_native_plan::codegen_helpers::parse_subst_template(inner, self.lexer_config())
            {
                Some(parts) => self.emit_subst_parts(&parts),
                // Unparseable template (e.g. a bare `$` with no name): literal.
                None => self.push_decoded_literal(inner),
            }
            return false;
        }
        // Bare text (no delimiters): a literal, backslash-decoded.
        if text.contains('\\') {
            self.push_decoded_literal(text);
        } else {
            self.push_lit(text);
        }
        false
    }

    /// Emit the parts of a substituted double-quoted word, leaving one value on
    /// the stack: each part pushes its value (literal / variable load / command
    /// substitution), and >1 part is joined with `strConcat`. Mirrors the
    /// command-argument interpolation path, reused for `"…"` expr operands.
    fn emit_subst_parts(&mut self, parts: &[tcl_native_plan::codegen_helpers::SubstPart]) {
        use tcl_native_plan::codegen_helpers::SubstPart;
        if parts.is_empty() {
            self.push_lit("");
            return;
        }
        for part in parts {
            match part {
                // A decoded fragment is finished text, never source — see
                // `push_compiled_word`, whose fragment rule this is.
                SubstPart::Lit(t) => self.push_lit_exact(t),
                SubstPart::ByteLit(bytes) => self.push_lit_bytes_exact(bytes),
                SubstPart::Var(name) => self.load_var(name),
                SubstPart::LiteralElement { base, key } => self.load_literal_element(base, key),
                SubstPart::Expression(expression) => self.emit_expression_substitution(expression),
                SubstPart::Cmd(cmd_text) => self.emit_inline_cmd_subst(cmd_text),
            }
        }
        if parts.len() > 1 {
            self.emit(
                Op::STR_CONCAT1,
                vec![Operand::Imm(i32::try_from(parts.len()).unwrap_or(i32::MAX))],
            );
        }
    }

    /// Emit a `Binary` expression — short-circuits `&&` / `||`
    /// (with synthetic labels) and falls back to exprStk for
    /// operators without a direct opcode.
    ///
    /// `depth` is the `Binary` node's own `ExprNode` nesting level; the
    /// operands are emitted one level deeper; `emit_expr` guards the cap.
    fn emit_expr_binary(
        &mut self,
        node: &ExprNode,
        op: BinOp,
        left: &ExprNode,
        right: &ExprNode,
        depth: u32,
    ) {
        match op {
            BinOp::And => {
                let false_lbl = self.fresh_label("and_f");
                let end_lbl = self.fresh_label("and_end");
                self.emit_expr_at(left, depth + 1);
                self.emit(Op::JUMP_FALSE4, vec![Operand::Label(false_lbl.clone())]);
                self.emit_expr_at(right, depth + 1);
                self.emit(Op::JUMP_FALSE4, vec![Operand::Label(false_lbl.clone())]);
                self.push_lit("1");
                self.emit(Op::JUMP4, vec![Operand::Label(end_lbl.clone())]);
                self.place_label(&false_lbl);
                self.push_lit("0");
                self.place_label(&end_lbl);
            }
            BinOp::Or => {
                let true_lbl = self.fresh_label("or_t");
                let end_lbl = self.fresh_label("or_end");
                self.emit_expr_at(left, depth + 1);
                self.emit(Op::JUMP_TRUE4, vec![Operand::Label(true_lbl.clone())]);
                self.emit_expr_at(right, depth + 1);
                self.emit(Op::JUMP_TRUE4, vec![Operand::Label(true_lbl.clone())]);
                self.push_lit("0");
                self.emit(Op::JUMP4, vec![Operand::Label(end_lbl.clone())]);
                self.place_label(&true_lbl);
                self.push_lit("1");
                self.place_label(&end_lbl);
            }
            _ => {
                if let Some(bc) = Op::from_binop(op) {
                    self.emit_expr_at(left, depth + 1);
                    self.emit_expr_at(right, depth + 1);
                    self.emit(bc, vec![]);
                } else {
                    self.push_lit(&render_expr(node));
                    self.emit(Op::EXPR_STK, vec![]);
                }
            }
        }
    }

    /// The `expr` operator surface of the release being compiled for, or
    /// `None` when the compile named no dialect — or named one the catalogue
    /// does not know.
    ///
    /// Resolved from [`CodegenCtx::dialect`] — the compile's own dialect, the
    /// same fact `numbers`/`escapes` come from — rather than from the
    /// registry's profile, which a caller may not have set (the VM's compile
    /// service passes a default-built registry beside a pinned dialect).
    ///
    /// The `None` is an abstention, not a permissive default resolved to
    /// plain `tcl`. That fallback profile is *not* silent on the question:
    /// its point is the Tcl ladder, which is not iRules, so asking it would
    /// answer "this dialect has no `contains`" for a compile
    /// that never said which dialect it was. With no dialect in hand the
    /// operator set is unknown, so nothing is gated and a dialect-less compile
    /// keeps exactly the surface it had.
    fn expr_surface(&self) -> Option<RuntimeExprSurface> {
        self.dialect.map(RuntimeExprSurface::for_profile)
    }

    /// Emit an expression tree, reporting whether the value it leaves on the
    /// stack is already canonically numeric — the caller emits
    /// `tryCvtToNumeric` when this is `false` and the context requires numeric
    /// coercion.
    ///
    /// Public entry point: the top of an expression tree is nesting depth
    /// `0`; the recursion cap lives in [`Self::emit_expr_at`].
    ///
    /// An operator the target release's `expr` grammar does not have is not
    /// specialised at all. The compiled and interpreted paths
    /// otherwise apply opposite dialect discipline: `Op::from_binop` is total
    /// over `BinOp`, so `expr {2 ** 3}` compiled *for* 8.4 would emit `expon`
    /// and the emulating VM would execute it, while the same source reached
    /// through `exprStk` is rejected by [`RuntimeExprSurface::validate`] as C
    /// Tcl rejects it. Refusing to specialise routes the whole expression back
    /// through `exprStk`, so the one gate — the registry's, on the release's
    /// own operator table — decides both, and the failure is the interpreter's
    /// (`invalid bareword "**"`, `TCL PARSE EXPR BAREWORD`) rather than a
    /// second diagnostic invented here. It is the lowering fallback pattern:
    /// codegen inlines only what the target release can run. A compile that
    /// named no dialect has no release to gate against and is left alone —
    /// see [`Self::expr_surface`].
    pub fn emit_expr(&mut self, node: &ExprNode) -> bool {
        if self
            .expr_surface()
            .is_some_and(|surface| surface.validate(node).is_err())
        {
            self.push_lit(&render_expr(node));
            self.emit(Op::EXPR_STK, vec![]);
            return false;
        }
        self.emit_prepared_expr(node)
    }

    fn emit_prepared_expr(&mut self, node: &ExprNode) -> bool {
        // The release compiles an expression, and the commands in it, even in
        // a command it evaluates without compiling.
        self.expr_depth += 1;
        let emitted = self.emit_prepared_expr_at_depth(node);
        self.expr_depth -= 1;
        emitted
    }

    fn emit_prepared_expr_at_depth(&mut self, node: &ExprNode) -> bool {
        let bindings = tcl_binding::math_function_binding::ExpressionMathBindings::for_origin(
            &self.math_invocations,
            self.math_source.as_deref(),
            self.math_expression_base,
        )
        .with_preparations(&self.expression_preparations);
        let preparation = bindings.preparation().cloned();
        if bindings.is_positioned() {
            let Some(preparation) = preparation else {
                // Missing normal-evaluation evidence does not discard an
                // independently admitted original compiler program. This door
                // retains its own words, registration and evaluation policy.
                if self.emit_retained_native_expression() {
                    return false;
                }
                // Keep the original expression intact so native entry validation
                // happens before substitutions, including runtime-lazy branches.
                self.refuse_native_dependency();
                self.push_lit_verbatim(&render_expr(node));
                self.emit(Op::EXPR_STK, vec![]);
                return false;
            };
            let Some(mut context) = self.fold_policy().preparation_context() else {
                self.push_lit_verbatim(preparation.witness.source());
                self.emit(Op::EXPR_STK, vec![]);
                return false;
            };
            context.lexer_grammar = self.lexer_config().grammar_over(context.lexer_grammar);
            if bindings.preparation_for_context(&context).is_none()
                || !self.retain_expression_preparations(std::slice::from_ref(&preparation))
            {
                self.push_lit_verbatim(preparation.witness.source());
                self.emit(Op::EXPR_STK, vec![]);
                return false;
            }
            let previous = self
                .active_expression_preparation
                .replace(preparation.witness);
            let tree = self
                .active_expression_preparation
                .as_ref()
                .unwrap()
                .tree()
                .clone();
            let numeric = self.emit_prepared_native_tree(&tree);
            self.active_expression_preparation = previous;
            return numeric;
        }
        self.emit_expr_at(node, 0)
    }

    fn emit_prepared_native_tree(&mut self, tree: &ExprNode) -> bool {
        let native_fixed = self.fold_policy().invocation_dialect.is_some_and(|native| {
            tcl_registry::mathfunc::native_function_dispatch(native)
                == Some(tcl_registry::mathfunc::NativeMathFunctionDispatch::FixedTable)
        });
        if native_fixed {
            // Fixed-table preparation proves entry validation, not permission
            // to replace executed numeric operations or selected literal
            // objects with a compiler-pooled canonical string. Retain the
            // native result recipe as well as its mathematical contents.
            let source = self
                .active_expression_preparation
                .as_ref()
                .unwrap()
                .source()
                .to_owned();
            self.push_lit_verbatim(&source);
            self.emit(Op::EXPR_STK, vec![]);
            false
        } else {
            self.emit_expr_at(tree, 0)
        }
    }

    /// Emit an `expr` math-function call, or defer the whole call to
    /// `exprStk` when the target release does not dispatch one as a command.
    ///
    /// TIP 232 (Tcl 8.5) made `expr`'s math functions ordinary
    /// `tcl::mathfunc::*` commands, which is what the invocation below lowers
    /// to. Tcl 8.4 predates it: its builtins live in a fixed C function table
    /// and no such command exists, so `expr {sqrt($x)}` — which `tclsh8.4`
    /// evaluates to `2.0` — compiled to `invalid command name
    /// "tcl::mathfunc::sqrt"` (#1944). The dispatch mechanism is the
    /// registry's fact, read from the same [`RuntimeExprSurface`] owner the
    /// interpreted `ExprEval::call` consults, never from a release comparison
    /// here.
    ///
    /// Anything but the open command table defers the call whole to `exprStk`
    /// — the lowering fallback pattern. The interpreter then reaches 8.4's
    /// fixed table through that one registry gate, and a name absent from it
    /// ([`MathFunctionCallTarget::FixedTableMiss`]) raises C's `unknown math
    /// function` rather than a command-lookup miss invented here. A compile
    /// that named no dialect has no release to gate against — see
    /// [`Self::expr_surface`].
    fn emit_expr_call(
        &mut self,
        node: &ExprNode,
        function: &str,
        args: &[ExprNode],
        depth: u32,
    ) -> bool {
        if self.invocation_dialect.is_some_and(|native| {
            tcl_registry::mathfunc::native_function_dispatch(native)
                != Some(tcl_registry::mathfunc::NativeMathFunctionDispatch::CommandTable)
        }) || self.invocation_dialect.is_none()
            && self.expr_surface().is_some_and(|surface| {
                !matches!(
                    surface.math_function_call_target(function),
                    MathFunctionCallTarget::CommandTable
                )
            })
        {
            self.push_lit(&render_expr(node));
            self.emit(Op::EXPR_STK, vec![]);
            return false;
        }
        let rooted = tcl_registry::mathfunc::qualified_name(function);
        let relative = tcl_syntax::naming::unroot_rooted_key(&rooted)
            .expect("constructed math function label has a root marker");
        self.push_lit(relative);
        for arg in args {
            self.emit_expr_at(arg, depth + 1);
        }
        // invokeStk1 has a 1-byte operand; switch to invokeStk4 when
        // arg_count exceeds u8 to avoid truncation.
        let arg_count = bytecode_imm(1 + args.len());
        let op = if arg_count < 256 {
            Op::INVOKE_STK1
        } else {
            Op::INVOKE_STK4
        };
        self.emit_comment(op, vec![Operand::Imm(arg_count)], "");
        false
    }

    /// Depth-carrying core of [`Self::emit_expr`] — see that method's
    /// contract. `depth` is this node's `ExprNode` nesting level.
    /// Record only implicit call proofs reached by a successful integer fold.
    /// Querying a skipped lazy branch must not install an artifact dependency.
    fn fold_integer_expression(&mut self, node: &ExprNode) -> Option<TclValue> {
        if self.math_source.is_some()
            && self.math_expression_base.is_some()
            && self.active_expression_preparation.is_none()
        {
            return None;
        }
        let bindings = tcl_binding::math_function_binding::ExpressionMathBindings::for_origin(
            &self.math_invocations,
            self.math_source.as_deref(),
            self.math_expression_base,
        );
        let consumed = std::cell::RefCell::new(Vec::new());
        let query = |function: &str, start: u32| {
            let Some(proof) = bindings.proved_invocation(function, start) else {
                return false;
            };
            if let Some(required) = proof.fixed_prerequisite()
                && self
                    .math_table_prerequisite
                    .as_ref()
                    .is_some_and(|existing| existing != required)
            {
                return false;
            }
            if let Some(required) = proof.fixed_prerequisite()
                && consumed.borrow().iter().any(
                    |previous: &tcl_binding::command_binding::SourceMathInvocation| {
                        previous
                            .fixed_prerequisite()
                            .is_some_and(|existing| existing != required)
                    },
                )
            {
                return false;
            }
            consumed.borrow_mut().push(proof.clone());
            true
        };
        let value =
            eval_tcl_expr_with_math_bindings(node, &Env::new(), self.fold_policy(), &query)?;
        if !matches!(value, TclValue::Int(_)) {
            return None;
        }
        if !self.retain_math_invocations(&consumed.into_inner()) {
            return None;
        }
        Some(value)
    }

    fn emit_expr_at(&mut self, node: &ExprNode, depth: u32) -> bool {
        // Native-stack safety net. Past the cap, stop recursing
        // (and stop the const-folding walk below, which itself descends the
        // whole subtree): push a placeholder so the stack contract — exactly
        // one value left on TOS — still holds, and report a non-canonical
        // (possibly-string) result so any caller stays conservative. Only
        // reachable from an `ExprNode` tree nested past 256 levels, which the
        // Pratt parser never produces (it caps at `MAX_EXPR_DEPTH`, degrading
        // to `Raw`); this guards any test-only or future direct-tree caller.
        if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
            self.push_lit("0");
            return false;
        }
        // Codegen-time constant folding, mirroring C Tcl's compile-time expr
        // folding: a compound subexpression whose value is a constant integer
        // collapses to a single `push`. Recursion makes this fire on constant
        // *subexpressions* too (`$x + (1+2)` → `loadScalar; push "3"; add`),
        // exactly as tclsh does. Only `Binary`/`Unary` integer results are
        // folded — `eval_tcl_expr` over an empty env returns `None` for any
        // node that reads a variable or runs a command, so substitutions are
        // never mis-folded; float results are left to the normal path
        // (their string formatting is the runtime's job). Literals keep their
        // own arm (the caller's `tryCvtToNumeric` / invalid-prefix handling).
        let foldable = node.is_foldable_operation();
        let compiler_pools_constants =
            self.fold_policy()
                .preparation_context()
                .and_then(|context| {
                    tcl_registry::runtime_expr_validation::native_expression_constant_pooling(
                        context.native_syntax,
                    )
                })
                == Some(true);
        // A computed `INT64_MIN` has no literal under 8.4 and 8.5, whose own
        // string rep of it is `-8`, so the operation stays.
        if foldable
            && compiler_pools_constants
            && let Some(TclValue::Int(i)) = self.fold_integer_expression(node)
            && let Some(text) = tcl_syntax::number::spell_wide(i, self.fold_policy().spelling())
        {
            self.push_lit(&text);
            return true;
        }
        // A constant operator subexpression left unfolded may still be one C
        // folds and fails to: mark its operations so an error they raise is
        // reported as that fold failure. A statement evaluated directly
        // evaluates its expressions as it runs, with no fold to fail.
        if foldable
            && self.vm_release().raises_folded_expr_errors()
            && node.is_constant()
            && !self.in_direct_statement()
        {
            let start = self.instructions.len();
            let emitted = self.emit_expr_operation(node, depth);
            for instruction in &mut self.instructions[start..] {
                instruction.error_origin = tcl_bytecode::ErrorOrigin::ConstantFold;
            }
            return emitted;
        }
        self.emit_expr_operation(node, depth)
    }

    /// [`Self::emit_expr_at`] past constant folding.
    fn emit_expr_operation(&mut self, node: &ExprNode, depth: u32) -> bool {
        match node {
            ExprNode::Literal { text, .. } => self.emit_expr_literal(text),

            ExprNode::String { text, .. } => self.emit_expr_string(text),
            // A word already reduced to its value: pushed by the word-value
            // rule, not re-read as expression source. A braced word's value is
            // literal outright; anything else keeps whatever substitution the
            // runtime still owns.
            ExprNode::CompiledWord { text, braced } => {
                if *braced {
                    self.push_lit_verbatim(text);
                } else if tcl_syntax::word_rules::whole_braced_word(text).is_some() {
                    // The value looks like a braced word, so deferring it to
                    // the runtime is not an option in either direction: the
                    // VM's `subst_word` would strip a layer that was never
                    // source *and* suppress the substitution the word still
                    // owes. Resolve it here instead — `emit_value` decomposes
                    // the word into its literal / `$var` / `[cmd]` parts and
                    // concatenates, which is the only reading that gets both
                    // halves right. `switch -- "{$x}"` is the case: value
                    // `{${x}}`, which must compare as `{7}`.
                    self.emit_value(text, true);
                } else {
                    self.push_compiled_word(text);
                }
                false
            }

            ExprNode::Var { text, .. } => {
                if !self.emit_variable_reference(text) {
                    self.push_lit_verbatim(text);
                    self.emit(Op::EXPR_STK, vec![]);
                }
                false
            }

            ExprNode::Binary { op, left, right } => {
                self.emit_expr_binary(node, *op, left, right, depth);
                true
            }

            ExprNode::Unary { op, operand } => {
                if let Some(bc) = Op::from_unaryop(*op) {
                    self.emit_expr_at(operand, depth + 1);
                    self.emit(bc, vec![]);
                } else {
                    self.push_lit(&render_expr(node));
                    self.emit(Op::EXPR_STK, vec![]);
                }
                true
            }

            ExprNode::Ternary {
                condition,
                true_branch,
                false_branch,
            } => {
                let false_lbl = self.fresh_label("tern_f");
                let end_lbl = self.fresh_label("tern_end");
                self.emit_expr_at(condition, depth + 1);
                self.emit(Op::JUMP_FALSE4, vec![Operand::Label(false_lbl.clone())]);
                let true_numeric = self.emit_expr_at(true_branch, depth + 1);
                self.emit(Op::JUMP4, vec![Operand::Label(end_lbl.clone())]);
                self.place_label(&false_lbl);
                let false_numeric = self.emit_expr_at(false_branch, depth + 1);
                self.place_label(&end_lbl);
                true_numeric && false_numeric
            }

            ExprNode::Raw { text } => {
                if !self.emit_variable_reference(text) {
                    self.push_lit(text);
                    self.emit(Op::EXPR_STK, vec![]);
                    return false;
                }
                false
            }

            ExprNode::Call { function, args, .. } => {
                self.emit_expr_call(node, function, args, depth)
            }

            ExprNode::Command { text, .. } => {
                // A `[…]` operand is a *word*: C compiles it with
                // `TclCompileTokens` and takes the command's result as the
                // operand value (`tclCompExpr.c`'s `OT_TOKENS` leaf) — it never
                // re-parses that result. The non-verbatim push below performs the
                // substitution at runtime, so the value is already the operand;
                // an `exprStk` after it would evaluate the *result* a second
                // time as an expression (`expr {[set x]}` with `x` = `1+2`
                // would give `3`, and `expr {"set" in [info commands]}` would
                // work only while
                // `exprStk` handed an unparsable expression back unchanged).
                self.push_lit(text);
                // Place the deferred `<cond>` startCommand
                // end label after the command-substitution instructions
                // so the startCommand covers the ExprCommand body.
                if let Some(label) = self.pending_cond_end_label.take() {
                    self.place_label(&label);
                }
                false
            }
        }
    }
}
