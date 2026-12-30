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

//! The runtime's `expr` value operations — a thin [`tcl_syntax::expr::ExprOps`]
//! implementation over the numeric tower ([`crate::bignum`]). The evaluation
//! *walk* (operator dispatch, short-circuit `&&`/`||`, `?:`, the
//! numeric-vs-string comparison rule, `eq`/`ne`/`in`/`ni`) is **shared** with the
//! compiler via `tcl-syntax` (the same way the lexer/parser are shared); only the
//! value-type-specific bits live here — the tower arithmetic, `Tcl_Obj`
//! construction, `$var`/`[cmd]` resolution, and boolean coercion.
//!
//! `$var`/`[cmd]` resolve through caller closures (the interp wires its frame +
//! eval machinery; tests use mocks). Refcounts are managed by the [`Owned`] RAII
//! guard so every early return in the shared walk releases cleanly.
//!
//! See `list.rs` for the module-level `not_unsafe_ptr_arg_deref` rationale.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use core::cmp::Ordering;

use std::rc::Rc;

use crate::bignum::{self, ArithError};
pub use crate::obj::Owned;
use crate::obj::{self, TclObj, TclObjType};
use crate::typed_value::computes_with_nan;
use tcl_syntax::expr::errors::{OperandDesc, OperandSide};
use tcl_syntax::expr::mathfunc::MathFuncError;
use tcl_syntax::expr::{eval, BinOp, ExprNode, ExprOps, NumericCompare, UnaryOp};

// `TCL_EXPR_TYPE` — the parsed-expression internal rep.

/// What an expression was read for: a release and its registry validation, and
/// whether its value is the result of a compiled `expr`
/// ([`keep_result_spellings`]).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ExprReading {
    pub version: tcl_dialect::TclVersion,
    pub result: bool,
}

/// The expression cache's backing: the parsed AST, plus what it was read for.
///
/// The AST is behind an [`Rc`] so a reader takes an owning handle before
/// evaluating. Evaluation runs `[cmd]` substitutions, and one of those can
/// shimmer the very object the AST is cached on (a numeric read of an unshared
/// condition object, say); the strong reference makes that harmless instead of
/// a use-after-free.
struct CachedExpr {
    node: Rc<ExprNode>,
    reading: ExprReading,
}

/// The `expr` type descriptor — a condition or operand's parsed, validated AST.
///
/// There is deliberately **no** `update_string_proc`: this rep is only ever
/// attached to an object that already carries its spelling, and nothing mutates
/// the AST, so the string rep stays the authority and is never regenerated from
/// the tree. [`obj::change_type`] keeps that spelling across the shimmer, and
/// any later string mutation frees this rep exactly like any other — which is
/// precisely the invalidation the cache needs.
pub static TCL_EXPR_TYPE: TclObjType = TclObjType {
    name: c"expr".as_ptr(),
    free_int_rep_proc: Some(expr_free),
    dup_int_rep_proc: Some(expr_dup),
    update_string_proc: None,
    set_from_any_proc: None,
};

extern "C" fn expr_free(obj: *mut TclObj) {
    let p = obj::internal_rep(obj) as usize as *mut CachedExpr;
    if p.is_null() {
        return;
    }
    // SAFETY: `obj` has the expr type, so its rep is the box `cache_expr` made.
    unsafe { drop(Box::from_raw(p)) };
}

extern "C" fn expr_dup(src: *mut TclObj, dup: *mut TclObj) {
    // SAFETY: `src` has the expr type; the copy shares the immutable AST.
    unsafe {
        let src_ref = &*(obj::internal_rep(src) as usize as *const CachedExpr);
        let boxed = Box::new(CachedExpr {
            node: Rc::clone(&src_ref.node),
            reading: src_ref.reading,
        });
        obj::change_type(dup, &TCL_EXPR_TYPE, Box::into_raw(boxed) as usize as u64);
    }
}

/// The AST cached on `obj`, if it was read for the same purpose.
///
/// A release change (an embedder pinning another emulated Tcl) invalidates the
/// entry: the *parse* runs over the union grammar and is release-neutral, but
/// the registry validation that admitted it is not, so a cached tree is only
/// reusable under the release it was admitted for.
pub(crate) fn cached_expr(obj: *mut TclObj, reading: ExprReading) -> Option<Rc<ExprNode>> {
    if !core::ptr::eq(obj::obj_type_ptr(obj), &TCL_EXPR_TYPE) {
        return None;
    }
    // SAFETY: the type check above proves the rep is a live `CachedExpr` box.
    let cached = unsafe { &*(obj::internal_rep(obj) as usize as *const CachedExpr) };
    (cached.reading == reading).then(|| Rc::clone(&cached.node))
}

/// Cache a parsed and validated AST on `obj` so the next evaluation of the same
/// condition object reuses it instead of re-lexing its text.
///
/// Only a **plain string** that already carries its spelling is shimmered. That
/// is the shape every literal condition word has, and refusing the rest keeps
/// the cache from destroying a list/dict/numeric rep another holder still wants
/// — the same "may we cache" reasoning as the numeric write-back, one rung up.
pub(crate) fn cache_expr(obj: *mut TclObj, reading: ExprReading, node: &Rc<ExprNode>) {
    let is_cached = core::ptr::eq(obj::obj_type_ptr(obj), &TCL_EXPR_TYPE);
    if !(obj::is_plain_string(obj) || is_cached) || !obj::has_string_rep(obj) {
        return;
    }
    let boxed = Box::new(CachedExpr {
        node: Rc::clone(node),
        reading,
    });
    obj::change_type(obj, &TCL_EXPR_TYPE, Box::into_raw(boxed) as usize as u64);
}

#[cfg(test)]
thread_local! {
    /// Test hook: how many expression *parses* have run since the last reset.
    /// The cache's whole job is to keep this from growing per evaluation.
    static EXPR_PARSE_COUNT: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

/// Test hook: record that the parser ran.
#[cfg(test)]
pub(crate) fn note_expr_parse() {
    EXPR_PARSE_COUNT.with(|c| c.set(c.get() + 1));
}

/// Test hook: reset the parse counter and read it back.
#[cfg(test)]
pub(crate) fn reset_expr_parse_count() {
    EXPR_PARSE_COUNT.with(|c| c.set(0));
}

/// Test hook: expression parses since [`reset_expr_parse_count`].
#[cfg(test)]
pub(crate) fn expr_parse_count() -> u64 {
    EXPR_PARSE_COUNT.with(core::cell::Cell::get)
}

/// An expr-evaluation error: Tcl's verbatim message bytes plus an optional
/// `-errorcode` (a pre-formatted list, e.g. `ARITH DIVZERO {divide by zero}`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExprError {
    pub msg: Vec<u8>,
    pub code: Option<Vec<u8>>,
}

impl ExprError {
    fn msg(s: &[u8]) -> ExprError {
        ExprError {
            msg: s.to_vec(),
            code: None,
        }
    }
    /// An error from owned message bytes (no `-errorcode`).
    pub fn from_bytes(m: Vec<u8>) -> ExprError {
        ExprError { msg: m, code: None }
    }
    /// An error from message bytes plus an optional `-errorcode` (an empty code
    /// is treated as none).
    pub fn from_parts(m: Vec<u8>, code: Vec<u8>) -> ExprError {
        ExprError {
            msg: m,
            code: (!code.is_empty()).then_some(code),
        }
    }
    /// An error with an explicit `-errorcode`.
    fn with_code(m: &[u8], code: &[u8]) -> ExprError {
        ExprError {
            msg: m.to_vec(),
            code: Some(code.to_vec()),
        }
    }
}

pub(crate) fn arith_err(e: ArithError) -> ExprError {
    match e {
        ArithError::NonNumeric => {
            ExprError::msg(b"can't use non-numeric string as operand of arithmetic")
        }
        ArithError::NonInteger => {
            ExprError::msg(b"can't use floating-point value as operand of bitwise op")
        }
        // C stamps the arithmetic `-errorcode`s (`tclExecute.c`).
        ArithError::DivideByZero => {
            ExprError::with_code(b"divide by zero", b"ARITH DIVZERO {divide by zero}")
        }
        // `0 ** negative` is a *domain* error in C, not a division by zero
        // (tclsh 8.6/9.0: `-errorcode ARITH DOMAIN`).
        ArithError::ZeroToNegativePower => ExprError::with_code(
            b"exponentiation of zero by negative power",
            b"ARITH DOMAIN {exponentiation of zero by negative power}",
        ),
        // C's `TclExprFloatError` for a produced NaN (`tclExecute.c`).
        ArithError::NanResult => ExprError::with_code(
            b"domain error: argument not in valid range",
            b"ARITH DOMAIN {domain error: argument not in valid range}",
        ),
        ArithError::NegativeShift => ExprError::msg(b"negative shift argument"),
        ArithError::ExponentTooLarge => ExprError::msg(b"exponent too large"),
        ArithError::TooLargeToRepresent => ExprError::msg(b"integer value too large to represent"),
        ArithError::Alloc => ExprError::msg(b"out of memory"),
    }
}

/// C's `IllegalExprOperandType` (`tclExecute.c`), through the shared owner
/// [`tcl_syntax::expr::errors`]: the *wording* is a release axis (9.0 names
/// the value and the side, 8.4-8.6 name neither and have no list branch),
/// while the `-errorcode ARITH DOMAIN <description>` is invariant.
fn operand_type_err(desc: OperandDesc, value: &[u8], side: OperandSide, op: &[u8]) -> ExprError {
    let release = tcl_syntax::expr::errors::ambient_release();
    let value = String::from_utf8_lossy(value);
    let message = tcl_syntax::expr::errors::illegal_operand_message(
        desc,
        &value,
        side,
        &String::from_utf8_lossy(op),
        release,
    );
    let code = tcl_syntax::expr::errors::illegal_operand_error_code(desc, &value, release);
    ExprError::from_parts(message.into_bytes(), code.into_bytes())
}

/// How C describes `o` when an operator cannot use it: a NaN is a
/// "non-numeric floating-point value", a well-formed multi-element list is
/// 9.0's list branch, a double handed to an integer-only operator is a
/// "floating-point value", and anything else is a "non-numeric string".
fn operand_desc(o: *mut TclObj, float_operand: bool) -> OperandDesc {
    let bytes = obj::bytes_of(o);
    let text = String::from_utf8_lossy(&bytes);
    if float_operand {
        // 8.4 knows a NaN by its three letters alone.
        return if computes_with_nan() && text.eq_ignore_ascii_case("nan") {
            OperandDesc::NonNumericFloatingPointValue
        } else {
            OperandDesc::FloatingPointValue
        };
    }
    // `compare(o, o)` is `Unordered` exactly for a NaN (numeric but unusable).
    if matches!(bignum::compare(o, o), Some(NumericCompare::Unordered)) {
        return OperandDesc::NonNumericFloatingPointValue;
    }
    if let Some(value) =
        tcl_syntax::number::refused_range_double(&text, tcl_syntax::number::runtime_syntax())
    {
        return OperandDesc::for_c84_range_error(value);
    }
    if tcl_syntax::list::max_list_length(&text) > 1 && tcl_syntax::list::split_list(&text).is_ok() {
        return OperandDesc::List;
    }
    OperandDesc::NonNumericString
}

/// Map a binary operator to its source symbol (for operand-type errors).
fn binop_sym(op: BinOp) -> &'static [u8] {
    match op {
        BinOp::Add => b"+",
        BinOp::Sub => b"-",
        BinOp::Mul => b"*",
        BinOp::Div => b"/",
        BinOp::Mod => b"%",
        BinOp::Pow => b"**",
        BinOp::BitAnd => b"&",
        BinOp::BitOr => b"|",
        BinOp::BitXor => b"^",
        BinOp::LShift => b"<<",
        BinOp::RShift => b">>",
        _ => b"?",
    }
}

/// Build the operand-type error for a *binary* op: the offending operand is the
/// first one (left, then right) that is non-numeric (for `NonNumeric`) or a
/// float (for `NonInteger`). Other `ArithError`s keep their plain message.
fn binop_err(e: ArithError, op: BinOp, lp: *mut TclObj, rp: *mut TclObj) -> ExprError {
    let float = match e {
        ArithError::NonInteger => true,
        ArithError::NonNumeric => false,
        other => return arith_err(other),
    };
    // `NonInteger`: the float operand; `NonNumeric`: the non-numeric one.
    let left_bad = if float {
        bignum::is_numeric(lp) && !bignum::is_integer(lp)
    } else {
        !bignum::is_numeric(lp)
    };
    let (bad, side) = if left_bad {
        (lp, OperandSide::Left)
    } else {
        (rp, OperandSide::Right)
    };
    operand_type_err(
        operand_desc(bad, float),
        &obj::bytes_of(bad),
        side,
        binop_sym(op),
    )
}

impl Owned {
    /// Take an owning `+1` on a live object (e.g. a variable's store value).
    pub fn retain(obj: *mut TclObj) -> Self {
        // SAFETY: the expression caller passes a live object.
        unsafe { Self::retain_live(obj) }
    }
}

/// The evaluation context the tower `ExprOps` resolves `$var`/`[cmd]` through —
/// one `&mut` borrow (the interp implements this; tests use a mock). A single
/// trait (vs two closures) avoids double-borrowing the interp for var-read +
/// command-eval.
pub trait ExprCtx {
    /// Resolve a `$name` reference to an owned value, or `Err` (`can't read …`).
    fn read_var(&mut self, name: &str) -> Result<Owned, ExprError>;
    /// Where the next quoted or command operand starts in the expression.
    fn operand_at(&mut self, _start: u32) {}
    /// See [`ExprOps::turns_negated_jumps`].
    fn turns_negated_jumps(&self) -> bool {
        false
    }
    /// Evaluate a `[script]` (brackets stripped) to an owned result.
    fn eval_command(&mut self, script: &str) -> Result<Owned, ExprError>;
    /// Substitute the raw contents of a `"…"` operand — `$var`, `${var}`,
    /// `[cmd]`, and backslashes — exactly as a double-quoted word (C's
    /// expr parser quotes the operand and substitutes it). The default treats
    /// the contents literally (the standalone evaluator has no interp).
    fn subst_string(&mut self, inner: &str) -> Result<Owned, ExprError> {
        Ok(Owned::fresh(obj::new_string_bytes(inner.as_bytes())))
    }
    /// Evaluate a `func(args…)` math-function call. The interp routes this
    /// through the command table (`::tcl::mathfunc::func`, so user overrides
    /// win — the A3 contract); the standalone evaluator falls back to the shared
    /// [`dispatch_shared`] built-in dispatch.
    fn call_function(&mut self, name: &str, args: &[Owned]) -> Result<Owned, ExprError>;
}

/// The shared built-in math-function dispatch over the tower
/// ([`tcl_syntax::expr::mathfunc`]) — the fallback when a function isn't an
/// overridable command. `args` are the already-evaluated operands.
pub fn dispatch_shared(name: &str, args: &[Owned]) -> Result<Owned, ExprError> {
    use tcl_syntax::expr::mathfunc::{try_dispatch_with_backend_int_width, IntWidth, NumValue};
    let nums: Option<Vec<NumValue<crate::bignum::TowerMp>>> = args
        .iter()
        .map(|o| crate::bignum::as_math_num(o.as_ptr()))
        .collect();
    let nums = nums.ok_or_else(|| {
        let unread = args
            .iter()
            .find(|o| crate::bignum::as_math_num(o.as_ptr()).is_none())
            .map_or_else(Vec::new, |o| obj::bytes_of(o.as_ptr()));
        let (message, code) = tcl_syntax::expr::mathfunc::non_numeric_argument_error(
            &name.to_ascii_lowercase(),
            &String::from_utf8_lossy(&unread),
            tcl_syntax::expr::errors::ambient_release(),
        );
        ExprError::from_parts(message.into_bytes(), code.as_bytes().to_vec())
    })?;
    // The standalone evaluator has no interp to ask for a release, so it uses
    // the runtime's own target release (Tcl 9.0) for `int()`'s width; the
    // interp path resolves it from `Interp::runtime_version` in
    // `cmd_mathfunc`.
    match try_dispatch_with_backend_int_width(
        &name.to_ascii_lowercase(),
        &nums,
        IntWidth::Unbounded,
    ) {
        Ok(num) => Ok(Owned::fresh(crate::bignum::math_num_to_obj(num))),
        Err(MathFuncError::UnknownFunction) => {
            let mut m = b"unknown math function \"".to_vec();
            m.extend_from_slice(name.as_bytes());
            m.push(b'"');
            Err(ExprError::from_bytes(m))
        }
        Err(e) => Err(math_func_err(
            e,
            tcl_syntax::expr::errors::ambient_release(),
        )),
    }
}

/// A shared math-function refusal as this engine's error: C's verbatim
/// message and `-errorcode`. `Abstain` cannot occur here — the
/// runtime's backend has an arbitrary-precision rung and its release is
/// resolved — so it falls back to the generic domain error.
pub(crate) fn math_func_err(e: MathFuncError, release: tcl_dialect::TclVersion) -> ExprError {
    let message = e.message();
    if message.is_empty() {
        return ExprError::with_code(
            tcl_syntax::expr::errors::DOMAIN_MESSAGE.as_bytes(),
            tcl_syntax::expr::errors::DOMAIN_CODE.as_bytes(),
        );
    }
    ExprError::with_code(
        message.as_bytes(),
        e.error_code_for_release(release).as_bytes(),
    )
}

/// The tower [`ExprOps`] over an [`ExprCtx`].
struct TowerOps<'a> {
    ctx: &'a mut dyn ExprCtx,
}

impl ExprOps for TowerOps<'_> {
    type Value = Owned;
    type Error = ExprError;

    fn literal(&mut self, text: &str) -> Result<Owned, ExprError> {
        Ok(make_literal(text))
    }
    fn string(&mut self, inner: &str, substitutes: bool) -> Result<Owned, ExprError> {
        // Only a `"…"` operand substitutes; a `{…}` one is its text with its
        // backslash-newlines folded, as they are even inside braces (#2227).
        if !substitutes {
            let text = tcl_syntax::backslash::collapse_brace_continuations(inner.as_bytes());
            return Ok(Owned::fresh(obj::new_string_bytes(&text)));
        }
        self.ctx.subst_string(inner)
    }
    fn var(&mut self, name: &str) -> Result<Owned, ExprError> {
        self.ctx.read_var(name)
    }
    fn operand_at(&mut self, start: u32) {
        self.ctx.operand_at(start);
    }
    fn command(&mut self, script: &str) -> Result<Owned, ExprError> {
        self.ctx.eval_command(script)
    }
    fn call(&mut self, function: &str, args: Vec<Owned>) -> Result<Owned, ExprError> {
        // Resolve `func(…)` through the context: the interp routes it to the
        // command table (`::tcl::mathfunc::func`, so overrides/renames win — A3),
        // falling back to the shared built-in dispatch for the standalone case.
        float_result(self.ctx.call_function(function, &args)?)
    }

    fn arith(&mut self, op: BinOp, left: Owned, right: Owned) -> Result<Owned, ExprError> {
        let (lp, rp) = (left.as_ptr(), right.as_ptr());
        // "Anything to the one power is itself" (`tclExecute.c`), as it is spelt.
        if op == BinOp::Pow && bignum::is_integer_to_the_first(lp, rp) {
            return Ok(left);
        }
        let res = match op {
            BinOp::Add => bignum::add(lp, rp),
            BinOp::Sub => bignum::sub(lp, rp),
            BinOp::Mul => bignum::mul(lp, rp),
            BinOp::Div => bignum::div(lp, rp),
            BinOp::Mod => bignum::mod_(lp, rp),
            BinOp::Pow => bignum::pow(lp, rp),
            BinOp::BitAnd => bignum::band(lp, rp),
            BinOp::BitOr => bignum::bor(lp, rp),
            BinOp::BitXor => bignum::bxor(lp, rp),
            BinOp::LShift => bignum::shl(lp, rp),
            BinOp::RShift => bignum::shr(lp, rp),
            _ => return Err(ExprError::msg(b"unsupported operator")),
        };
        let release = tcl_syntax::expr::errors::ambient_release();
        if op == BinOp::Div
            && release.raises_float_range_errors()
            && bignum::read_double(rp) == Some(0.0)
            && bignum::read_double(lp).is_some()
        {
            return Err(arith_err(ArithError::DivideByZero));
        }
        // `left`/`right` stay alive until here, then release.
        float_result(Owned::fresh(res.map_err(|e| binop_err(e, op, lp, rp))?))
    }

    fn unary(&mut self, op: UnaryOp, value: Owned) -> Result<Owned, ExprError> {
        // A unary operand-type error names the value and the operator, with no
        // left/right qualifier (`as operand of "OP"`).
        let uerr = |e: ArithError, sym: &[u8]| -> ExprError {
            match e {
                ArithError::NonInteger => operand_type_err(
                    operand_desc(value.as_ptr(), true),
                    &obj::bytes_of(value.as_ptr()),
                    OperandSide::Unary,
                    sym,
                ),
                ArithError::NonNumeric => operand_type_err(
                    operand_desc(value.as_ptr(), false),
                    &obj::bytes_of(value.as_ptr()),
                    OperandSide::Unary,
                    sym,
                ),
                other => arith_err(other),
            }
        };
        match op {
            UnaryOp::Pos => {
                // Non-numeric AND NaN operands both raise for unary `+`
                // (tclsh: `expr {+NaN}` → "can't use non-numeric
                // floating-point value as operand").
                if !matches!(
                    bignum::compare(value.as_ptr(), value.as_ptr()),
                    Some(NumericCompare::Ordered(_))
                ) {
                    if let Some(nan) =
                        bignum::read_double(value.as_ptr()).filter(|_| computes_with_nan())
                    {
                        return Ok(Owned::fresh(obj::new_double_obj(nan)));
                    }
                    return Err(operand_type_err(
                        operand_desc(value.as_ptr(), false),
                        &obj::bytes_of(value.as_ptr()),
                        OperandSide::Unary,
                        b"+",
                    ));
                }
                as_computed(value)
            }
            UnaryOp::Neg => Ok(Owned::fresh(
                bignum::neg(value.as_ptr()).map_err(|e| uerr(e, b"-"))?,
            )),
            UnaryOp::BitNot => Ok(Owned::fresh(
                bignum::bnot(value.as_ptr()).map_err(|e| uerr(e, b"~"))?,
            )),
            UnaryOp::Not => match to_bool(value.as_ptr()) {
                Ok(b) => Ok(bool_obj(!b)),
                // A `!` operand that is neither boolean nor numeric is an
                // operand-type error (not the generic "expected boolean").
                Err(_) => Err(operand_type_err(
                    operand_desc(value.as_ptr(), false),
                    &obj::bytes_of(value.as_ptr()),
                    OperandSide::Unary,
                    b"!",
                )),
            },
            UnaryOp::WordNot => Err(ExprError::msg(b"unsupported operator")),
        }
    }

    fn compare_numeric(&mut self, left: &Owned, right: &Owned) -> Option<NumericCompare> {
        bignum::compare(left.as_ptr(), right.as_ptr())
    }
    fn compare_string(&mut self, left: &Owned, right: &Owned) -> Ordering {
        obj::bytes_of(left.as_ptr()).cmp(&obj::bytes_of(right.as_ptr()))
    }
    fn in_list(&mut self, needle: &Owned, list: &Owned) -> Result<bool, ExprError> {
        let hay = obj::bytes_of(list.as_ptr());
        let s = core::str::from_utf8(&hay).map_err(|_| ExprError::msg(b"invalid list"))?;
        let elems = tcl_syntax::list::split_list(s).map_err(|_| ExprError::msg(b"invalid list"))?;
        let n = obj::bytes_of(needle.as_ptr());
        Ok(elems.iter().any(|e| e.as_bytes() == n.as_slice()))
    }

    fn to_bool(&mut self, value: &Owned) -> Result<bool, ExprError> {
        to_bool(value.as_ptr())
    }
    fn turns_negated_jumps(&self) -> bool {
        self.ctx.turns_negated_jumps()
    }
    fn bool_value(&mut self, b: bool) -> Owned {
        bool_obj(b)
    }
    fn unsupported(&mut self, what: &str) -> ExprError {
        ExprError::from_bytes(what.as_bytes().to_vec())
    }
}

/// `node`, read from `source`, with each constant a compiled `expr` returns as
/// it was written as a word ([`tcl_syntax::expr::parser::keep_grouped_spellings`]).
pub(crate) fn keep_result_spellings(
    node: ExprNode,
    source: &str,
    parse: &dyn Fn(&str) -> ExprNode,
) -> ExprNode {
    let may_keep = matches!(
        node,
        ExprNode::Literal { .. } | ExprNode::String { .. } | ExprNode::Ternary { .. }
    );
    if !may_keep || !source.contains('(') {
        return node;
    }
    substitute_kept_words(tcl_syntax::expr::parser::keep_grouped_spellings(
        node, source, parse,
    ))
}

/// Replace the backslash sequences of the quoted words `node` returns.
fn substitute_kept_words(node: ExprNode) -> ExprNode {
    match node {
        ExprNode::CompiledWord { text, braced } => {
            let text = if braced {
                text
            } else {
                let decoded = tcl_syntax::backslash::decode_bytes(text.as_bytes());
                String::from_utf8_lossy(&decoded).into_owned()
            };
            ExprNode::CompiledWord { text, braced: true }
        }
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => ExprNode::Ternary {
            condition,
            true_branch: Box::new(substitute_kept_words(*true_branch)),
            false_branch: Box::new(substitute_kept_words(*false_branch)),
        },
        node => node,
    }
}

/// Whether the value of `node` is returned as it is and not read as a number
/// once more ([`ExprNode::is_computed`], a kept word included).
fn is_settled(node: &ExprNode) -> bool {
    match node {
        ExprNode::CompiledWord { .. } => true,
        ExprNode::Ternary {
            true_branch,
            false_branch,
            ..
        } => is_settled(true_branch) && is_settled(false_branch),
        node => node.is_computed(),
    }
}

/// Evaluate `node` over the tower, resolving `$var`/`[cmd]` via `ctx`.
pub fn eval_expr(node: &ExprNode, ctx: &mut dyn ExprCtx) -> Result<Owned, ExprError> {
    let value = eval_condition(node, ctx)?;
    if is_settled(node) {
        Ok(value)
    } else {
        as_computed(value)
    }
}

/// [`eval_expr`] for the condition of a compiled `if`, `while` or `for`,
/// which tests the value as it is.
pub fn eval_condition(node: &ExprNode, ctx: &mut dyn ExprCtx) -> Result<Owned, ExprError> {
    let mut ops = TowerOps { ctx };
    let value = eval(node, &mut ops)?;
    if computes_with_nan() && bignum::is_nan_operand(value.as_ptr()) {
        return Ok(value);
    }
    float_result(value)
}

/// `value`, or the error the release raises for a double it holds that is
/// not finite ([`tcl_syntax::expr::errors::float_result_error`]).
fn float_result(value: Owned) -> Result<Owned, ExprError> {
    let release = tcl_syntax::expr::errors::ambient_release();
    let refused = if bignum::is_integer(value.as_ptr()) {
        None
    } else {
        bignum::read_double(value.as_ptr())
            .and_then(|f| tcl_syntax::expr::errors::float_result_error(f, release))
    };
    match refused {
        Some((message, code)) => Err(ExprError::with_code(message.as_bytes(), code.as_bytes())),
        None => Ok(value),
    }
}

/// `value` as an expression returns it: a number is written anew from its
/// value, so `$x` holding `0x10` gives `16` and a NaN is
/// refused (C's `INST_TRY_CVT_TO_NUMERIC`).
fn as_computed(value: Owned) -> Result<Owned, ExprError> {
    use tcl_syntax::expr::errors::{DOMAIN_CODE, DOMAIN_MESSAGE};
    if bignum::is_nan_operand(value.as_ptr()) {
        return Err(ExprError::with_code(
            DOMAIN_MESSAGE.as_bytes(),
            DOMAIN_CODE.as_bytes(),
        ));
    }
    if !obj::has_string_rep(value.as_ptr()) {
        return Ok(value);
    }
    Ok(match bignum::as_math_num(value.as_ptr()) {
        // 8.4 has no integer past the wide range.
        Some(tcl_syntax::expr::mathfunc::NumValue::Big(_))
            if tcl_syntax::expr::errors::ambient_release() < tcl_dialect::TclVersion::V8_5 =>
        {
            value
        }
        Some(number) => Owned::fresh(bignum::math_num_to_obj(number)),
        None => value,
    })
}

/// Drive `::tcl::mathop::<op>` over the tower: the shared `tcl_cmd_core::mathop`
/// fold/chain logic, each primitive going through this runtime's `ExprOps` (so
/// the same bignum behaviour as `expr`). `args` are already-evaluated operands;
/// `ctx`'s `$var`/`[cmd]` resolution is never invoked (a trivial ctx suffices).
pub fn eval_mathop(
    op: &str,
    args: Vec<Owned>,
    ctx: &mut dyn ExprCtx,
) -> Result<Owned, tcl_cmd_core::mathop::MathopError<ExprError>> {
    let mut ops = TowerOps { ctx };
    tcl_cmd_core::mathop::eval(&mut ops, op, args)
}

// value helpers

/// Tcl boolean context (`Tcl_GetBooleanFromObj`) as an `expr` error: the
/// runtime's one typed-read owner ([`crate::typed_value::boolean`]) — the
/// shared boolean words by unique prefix, else any number against zero, a NaN
/// refused — with C's message and `-errorcode` carried into [`ExprError`].
pub(crate) fn to_bool(o: *mut TclObj) -> Result<bool, ExprError> {
    crate::typed_value::boolean(o).map_err(|e| ExprError::from_parts(e.message, e.code.to_vec()))
}

fn bool_obj(b: bool) -> Owned {
    Owned::fresh(obj::new_wide_int_obj(i64::from(b)))
}

/// Build an object from a literal token as it is spelt: `0x10 eq 16` is false,
/// `0x10 ** 1` is `0x10` and `yes` is `yes`. A number is read on use.
fn make_literal(text: &str) -> Owned {
    use tcl_syntax::number::{parse_whole, Number};
    match parse_whole(text) {
        Some(Number::Int(v)) if is_plain_decimal(text) => Owned::fresh(obj::new_wide_int_obj(v)),
        Some(Number::Nan { .. }) => Owned::fresh(obj::new_double_obj(f64::NAN)),
        _ => Owned::fresh(obj::new_string_bytes(text.as_bytes())),
    }
}

fn is_plain_decimal(text: &str) -> bool {
    text == "0" || (!text.starts_with('0') && text.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_syntax::expr::parser::parse_expr;

    /// A mock context: a `$var` table; `[cmd]` is unsupported in these tests.
    struct MockCtx(std::collections::HashMap<String, i64>);
    impl ExprCtx for MockCtx {
        fn read_var(&mut self, name: &str) -> Result<Owned, ExprError> {
            self.0
                .get(name)
                .map(|&v| Owned::fresh(obj::new_wide_int_obj(v)))
                .ok_or_else(|| ExprError::msg(b"can't read var"))
        }
        fn eval_command(&mut self, _script: &str) -> Result<Owned, ExprError> {
            Err(ExprError::msg(b"no commands"))
        }
        fn call_function(&mut self, name: &str, args: &[Owned]) -> Result<Owned, ExprError> {
            // No command table in the mock — use the shared built-in dispatch.
            dispatch_shared(name, args)
        }
    }

    fn ev(src: &str, vars: &[(&str, i64)]) -> Result<Vec<u8>, ExprError> {
        crate::counters::reset();
        let node = parse_expr(src, None);
        let mut ctx = MockCtx(vars.iter().map(|&(k, v)| (k.to_string(), v)).collect());
        let r = eval_expr(&node, &mut ctx)?;
        let out = obj::bytes_of(r.as_ptr());
        drop(r);
        assert_eq!(crate::counters::finalize(), 0, "leak");
        Ok(out)
    }

    fn ok(src: &str) -> Vec<u8> {
        ev(src, &[]).expect("eval")
    }

    #[test]
    fn arithmetic_and_precedence() {
        assert_eq!(ok("1 + 2 * 3"), b"7");
        assert_eq!(ok("(1 + 2) * 3"), b"9");
        assert_eq!(ok("2 ** 10"), b"1024");
        assert_eq!(ok("2 ** 64"), b"18446744073709551616"); // bignum
        assert_eq!(ok("7 / 2"), b"3");
        assert_eq!(ok("-7 / 2"), b"-4"); // floor
        assert_eq!(ok("7 % 3"), b"1");
        assert_eq!(ok("1 + 2.5"), b"3.5"); // double promotion
    }

    #[test]
    fn bitwise_and_shifts() {
        assert_eq!(ok("0xff & 0x0f"), b"15");
        assert_eq!(ok("12 | 3"), b"15");
        assert_eq!(ok("5 ^ 3"), b"6");
        assert_eq!(ok("~5"), b"-6");
        assert_eq!(ok("1 << 4"), b"16");
        assert_eq!(ok("256 >> 4"), b"16");
    }

    #[test]
    fn comparisons_numeric_and_string() {
        assert_eq!(ok("3 < 5"), b"1");
        assert_eq!(ok("5 <= 5"), b"1");
        assert_eq!(ok("3 == 3"), b"1");
        assert_eq!(ok("3 != 4"), b"1");
        assert_eq!(ok(r#""abc" eq "abc""#), b"1");
        assert_eq!(ok(r#""abc" ne "abd""#), b"1");
    }

    #[test]
    fn short_circuit_and_ternary() {
        assert_eq!(ok("1 && 0"), b"0");
        assert_eq!(ok("0 || 1"), b"1");
        assert_eq!(ok("!0"), b"1");
        assert_eq!(ok("1 ? 42 : 99"), b"42");
        assert_eq!(ok("0 ? 42 : 99"), b"99");
    }

    #[test]
    fn boolean_prefixes_share_the_canonical_converter() {
        for source in [
            "true", "tru", "t", "yes", "ye", "y", "false", "f", "no", "n", "off", "of",
        ] {
            assert_eq!(ok(source), source.as_bytes(), "{source}");
        }
        assert_eq!(ok("tru ? yes : no"), b"yes");
        assert_eq!(ok("!of"), b"1");
        assert!(ev("o", &[]).is_err(), "on/off share the prefix o");
    }

    #[test]
    fn variables_and_membership() {
        assert_eq!(ev("$x + $y", &[("x", 10), ("y", 32)]).unwrap(), b"42");
        assert_eq!(ev("$x * 2", &[("x", 21)]).unwrap(), b"42");
        assert_eq!(ok("3 in {1 2 3 4}"), b"1");
        assert_eq!(ok("9 ni {1 2 3 4}"), b"1");
    }

    #[test]
    fn math_functions() {
        // the shared tcl_syntax::expr::mathfunc dispatch, over the tower
        assert_eq!(ok("sqrt(4)"), b"2.0");
        assert_eq!(ok("max(1, 9, 3)"), b"9");
        assert_eq!(ok("min(5, 2)"), b"2");
        assert_eq!(ok("abs(-7)"), b"7");
        assert_eq!(ok("int(3.9)"), b"3");
        assert_eq!(ok("pow(2, 10)"), b"1024.0");
        // unknown function / domain error surface as errors
        assert!(ev("frobnicate(1)", &[]).is_err());
        assert!(ev("sqrt(-1)", &[]).is_err());
    }

    #[test]
    fn errors() {
        assert_eq!(
            ev("1 / 0", &[]),
            Err(ExprError::with_code(
                b"divide by zero",
                b"ARITH DIVZERO {divide by zero}"
            ))
        );
        assert!(ev("$missing + 1", &[]).is_err());
    }
}
