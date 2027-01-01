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

//! `expr` math functions, registered as `tcl::mathfunc::*` (the names the
//! compiler invokes and `ExprEval::call` routes to).

use num_bigint::BigInt;
use num_traits::Signed;
use tcl_runtime_api::Completion;
use tcl_syntax::expr::mathfunc::{IntWidth, NumValue, try_dispatch_for_release};
use tcl_syntax::number::{self, Number};

use crate::command::{completion_from_tcl_error, err_with_code};
use crate::interp::{Vm, err, ok};
use crate::value::Value;

/// Coerce `v` to a double for the classification predicates (`isnan` /
/// `isunordered` / …), which deliberately accept a literal `NaN` — inspecting
/// NaN/Inf is their purpose — even though a bare `NaN` is a domain error as an
/// ordinary operand.
/// `fpclassify floatValue` — the top-level command (`tclBasic.c`
/// `FloatClassifyObjCmd`): classify a number as zero / subnormal / normal /
/// infinite / nan. An integer coerces to its double value first (so `0` is
/// `zero`, any other integer `normal`); a non-number errors.
fn cmd_fpclassify(_vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [v] = args else {
        return err("wrong # args: should be \"fpclassify floatValue\"");
    };
    match num_or_nan(v) {
        Ok(d) => ok(Value::string(match d.classify() {
            std::num::FpCategory::Nan => "nan",
            std::num::FpCategory::Infinite => "infinite",
            std::num::FpCategory::Zero => "zero",
            std::num::FpCategory::Subnormal => "subnormal",
            std::num::FpCategory::Normal => "normal",
        })),
        Err(m) => err(m),
    }
}

fn num_or_nan(v: &Value) -> Result<f64, String> {
    if let Ok(d) = v.as_double() {
        return Ok(d);
    }
    match number::parse_whole(v.to_str().trim()) {
        Some(Number::Nan { .. }) => Ok(f64::NAN),
        // A bignum coerces to its nearest double (overflowing to ±Inf past the
        // double range), matching C's `Tcl_GetDoubleFromObj` — the same
        // `TclBignumToDouble` rounding the expr tower uses.
        Some(Number::Big { .. }) => {
            Ok(crate::expr::value_as_bigint(v).map_or(f64::NAN, |b| crate::expr::big_to_f64(&b)))
        }
        _ => Err(format!(
            "expected number but got {}",
            tcl_syntax::list::describe_bad_number(&v.to_str(), number::runtime_release())
        )),
    }
}

/// The message and `errorCode` C raises (`tclExecute.c`, errno `EDOM`) when a
/// math function's argument is out of range — `sqrt(-1)`, `acos(2)`, `fmod(x,0)`,
/// … . `isqrt` of a negative reuses the same code with its own message.
const DOMAIN_MSG: &str = "domain error: argument not in valid range";
const DOMAIN_CODE: &str = "ARITH DOMAIN {domain error: argument not in valid range}";

/// The `-errorcode` of a math function's non-numeric argument
/// (`expected number but got "x"`), from 8.5.
const VALUE_NUMBER_CODE: &str = "TCL VALUE NUMBER";

fn domain_err() -> Completion<Value> {
    err_with_code(DOMAIN_MSG, DOMAIN_CODE)
}

/// A shared math-function refusal as a VM completion, carrying C's verbatim
/// message and `-errorcode`: `ARITH IOVERFLOW` for an infinity
/// reaching an integer conversion, `TCL VALUE DOUBLE NAN` for a NaN operand,
/// `ARITH DOMAIN` otherwise. `Abstain` cannot occur here — the VM's backend
/// has an arbitrary-precision rung and its release is resolved — so it falls
/// back to the generic domain error, as do the two refusals the caller words
/// itself.
fn math_func_err(
    e: tcl_syntax::expr::mathfunc::MathFuncError,
    release: tcl_dialect::TclVersion,
) -> Completion<Value> {
    let message = e.message();
    if message.is_empty() {
        return domain_err();
    }
    err_with_code(message, e.error_code_for_release(release))
}

/// A [`num_or_nan`] failure as a completion, with C's `-errorcode`. A
/// message-only completion would have the right text for a NaN and an
/// infinity but leave `errorCode` as `NONE`.
fn num_err(message: String) -> Completion<Value> {
    use tcl_syntax::expr::errors;
    if message == errors::NAN_MESSAGE {
        err_with_code(message, errors::NAN_CODE)
    } else if message == errors::IOVERFLOW_MESSAGE {
        err_with_code(message, errors::IOVERFLOW_CODE)
    } else if message.starts_with("expected ") {
        err_with_code(message, VALUE_NUMBER_CODE)
    } else {
        err(message)
    }
}

/// Classify a typed value using Tcl's numeric tower, including NaN.
fn read_number(v: &Value) -> Option<NumValue<BigInt>> {
    if let Some(f) = v.double_rep() {
        return Some(NumValue::Float(f));
    }
    if let Ok(i) = v.as_int() {
        return Some(NumValue::Int(i));
    }
    if let Some(b) = crate::expr::value_as_bigint(v) {
        return Some(NumValue::Big(b));
    }
    if let Ok(f) = v.as_double() {
        return Some(NumValue::Float(f));
    }
    matches!(
        number::parse_whole(v.to_str().trim()),
        Some(Number::Nan { .. })
    )
    .then_some(NumValue::Float(f64::NAN))
}

/// Register Tcl 9.1's standalone numeric commands. The command surface
/// masks them in older dialects.
pub(crate) fn register_list_math(vm: &mut Vm) {
    use tcl_cmd_core::list_math::Command;
    vm.register("divmod", |vm, args| list_math(vm, args, Command::Divmod));
    vm.register("frexp", |vm, args| list_math(vm, args, Command::Frexp));
    vm.register("modf", |vm, args| list_math(vm, args, Command::Modf));
    vm.register("remquo", |vm, args| list_math(vm, args, Command::Remquo));
}

fn list_math(
    vm: &Vm,
    args: &[Value],
    command: tcl_cmd_core::list_math::Command,
) -> Completion<Value> {
    match command.eval(args, read_number, |v| v.to_str().to_string()) {
        Ok(pair) => ok(Value::list(Vec::from(pair.map(|value| match value {
            NumValue::Int(i) => Value::int(i),
            NumValue::Big(b) => crate::expr::big_value(&b),
            NumValue::Float(f) => Value::double(f),
        })))),
        Err(error) => vm.cmd_error(error),
    }
}

fn shared_math(name: &str, args: &[Value], release: tcl_dialect::TclVersion) -> Completion<Value> {
    let Some(spec) = tcl_syntax::expr::mathfunc::spec(name) else {
        return err(format!("invalid command name \"tcl::mathfunc::{name}\""));
    };
    let n = args.len();
    let min = usize::from(spec.arity.min);
    if n < min || spec.arity.max.is_some_and(|m| n > usize::from(m)) {
        return arity_err(name, n < min);
    }
    let nums: Result<Vec<NumValue<BigInt>>, Completion<Value>> = args
        .iter()
        .map(|v| {
            if let Some(number) = read_number(v).filter(|number| {
                !matches!((name, number), ("min" | "max", NumValue::Float(f)) if f.is_nan())
            }) {
                return Ok(number);
            }
            let (message, code) = tcl_syntax::expr::mathfunc::non_numeric_argument_error(
                name,
                &v.to_str(),
                tcl_syntax::expr::errors::ambient_release(),
            );
            Err(err_with_code(message, code))
        })
        .collect();
    let nums = match nums {
        Ok(nums) => nums,
        Err(e) => return e,
    };
    match try_dispatch_for_release(name, &nums, release) {
        Ok(NumValue::Int(i)) => ok(Value::int(i)),
        Ok(NumValue::Big(b)) => ok(crate::expr::big_value(&b)),
        Ok(NumValue::Float(f)) => {
            crate::expr::double_result(f).map_or_else(completion_from_tcl_error, ok)
        }
        Err(e) => math_func_err(e, release),
    }
}

/// The one builtin behind every `tcl::mathfunc::NAME`.
///
/// The invoked word's tail selects the function, exactly as
/// `runtime/rust`'s `cmd_mathfunc::mathfunc` reads it off `argv[0]` — so a
/// single fn pointer serves all of them and the registration loop below can
/// be driven straight off the shared name table. Both the ordinary command
/// path and the 8.4 fixed-table path
/// ([`Vm::invoke_fixed_math_builtin`](crate::interp::Vm)) set the invoked
/// name before calling, and the fixed-table path sets the *canonical*
/// registry key, so the tail is the function's own spelling either way.
///
/// Most functions fall through to [`shared_math`], which drives
/// `tcl_syntax::expr::mathfunc::dispatch_with_backend` — the same shared
/// implementation `expr` itself uses. The integer conversions
/// (`int`/`wide`/`entier`/`round`/`isqrt`) are shared arms too: the shared
/// seam has an exact float-to-bignum operation (`BigIntOps::from_f64_trunc`),
/// so `int(1e300)` and `round(1e300)` keep their exact answers there.
///
/// The arms named here are the ones whose VM bodies are deliberately *not*
/// the shared ones: `abs` takes an i128 fast path before the bignum rung,
/// `double` is the VM's own value coercion, `bool` accepts a boolean *word*
/// operand (`bool(tru)` is `1`, which `shared_math`'s numeric operand
/// conversion would refuse), and `rand`/`srand` carry interpreter state.
fn m_mathfunc(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let invoked = vm.invoked_name().unwrap_or_default();
    let name = invoked.rsplit("::").next().unwrap_or(invoked).to_owned();
    let int_width = IntWidth::for_tcl_version(vm.runtime_version());
    if vm.runtime_version().raises_float_range_errors() {
        return classic_mathfunc(vm, &name, args);
    }
    match name.as_str() {
        "abs" => m_abs(args),
        "double" => m_double(args),
        "bool" => m_bool(args),
        "srand" => m_srand(vm, args),
        "rand" => m_rand(vm, args),
        name => m_integer_conversion(name, args, int_width)
            .unwrap_or_else(|| shared_math(name, args, vm.runtime_version())),
    }
}

/// One argument of an 8.4 math function (`ExprUnaryFunc` and friends): a
/// 64-bit integer, a computed double, or text `strtod` reads in range, else
/// `None`.
fn classic_argument(v: &Value) -> Option<NumValue<BigInt>> {
    // A computed double is used as it is, unprinted; only text goes through
    // `strtod`'s range check.
    if let Some(d) = v.double_rep() {
        return Some(NumValue::Float(d));
    }
    if let Ok(i) = v.as_int() {
        return Some(NumValue::Int(i));
    }
    let s = v.to_str();
    match number::parse_whole(&s) {
        Some(Number::Double(_))
            if !number::is_out_of_range_double(&s, number::runtime_syntax()) =>
        {
            v.as_double().ok().map(NumValue::Float)
        }
        _ => number::classic_nan(&s).map(NumValue::Float),
    }
}

/// The math functions as 8.4's fixed table runs them (`tclExecute.c`
/// 8.4): its argument and arity errors, integer conversions bounded to 64
/// bits, and a double result checked as `TclExprFloatError` checks it.
fn classic_mathfunc(vm: &mut Vm, name: &str, args: &[Value]) -> Completion<Value> {
    // 2^63, the `(double) LONG_MAX` C compares against.
    const LIMIT: f64 = 9_223_372_036_854_775_808.0;
    let arity = match name {
        "rand" => 0,
        "atan2" | "fmod" | "hypot" | "pow" => 2,
        _ => 1,
    };
    if args.len() != arity {
        return err(if args.len() < arity {
            "too few arguments for math function"
        } else {
            "too many arguments for math function"
        });
    }
    if name == "rand" {
        return m_rand(vm, args);
    }
    let Some(nums) = args
        .iter()
        .map(classic_argument)
        .collect::<Option<Vec<_>>>()
    else {
        let bad = args.iter().find(|v| classic_argument(v).is_none());
        let (message, code) = tcl_syntax::expr::mathfunc::non_numeric_argument_error(
            name,
            &bad.map_or_default(|v| v.to_str().to_string()),
            vm.runtime_version(),
        );
        return err_with_code(message, code);
    };
    let is_nan = |number: &NumValue<BigInt>| matches!(number, NumValue::Float(f) if f.is_nan());
    if name != "srand" && nums.iter().any(is_nan) {
        return domain_err();
    }
    let overflow = || {
        err_with_code(
            tcl_syntax::expr::errors::IOVERFLOW_MESSAGE,
            tcl_syntax::expr::errors::IOVERFLOW_CODE,
        )
    };
    let to_long = |d: f64| {
        if d < -LIMIT || d > LIMIT {
            None
        } else if d >= LIMIT {
            Some(i64::MIN)
        } else {
            #[allow(clippy::cast_possible_truncation)]
            Some(d as i64)
        }
    };
    match (name, &nums[..]) {
        ("srand", [NumValue::Int(_)]) => m_srand(vm, args),
        ("srand", _) => err(format!("expected integer but got \"{}\"", args[0].to_str())),
        ("abs", [NumValue::Int(i)]) => i
            .checked_abs()
            .map_or_else(overflow, |abs| ok(Value::int(abs))),
        ("int" | "wide" | "round", [NumValue::Int(i)]) => ok(Value::int(*i)),
        ("int" | "wide", [NumValue::Float(d)]) => {
            to_long(d.trunc()).map_or_else(overflow, |i| ok(Value::int(i)))
        }
        ("round", [NumValue::Float(d)]) => {
            let away = if d.fract().abs() >= 0.5 {
                d.signum()
            } else {
                0.0
            };
            let rounded = d.trunc() + away;
            if rounded <= -LIMIT - 1.0 || rounded >= LIMIT {
                return overflow();
            }
            to_long(rounded).map_or_else(overflow, |i| ok(Value::int(i)))
        }
        ("double", [NumValue::Int(i)]) =>
        {
            #[allow(clippy::cast_precision_loss)]
            ok(Value::double(*i as f64))
        }
        ("double", [NumValue::Float(d)]) => ok(Value::double(*d)),
        _ => {
            let floats: Vec<NumValue<BigInt>> =
                nums.iter().map(|n| NumValue::Float(n.as_f64())).collect();
            match try_dispatch_for_release(name, &floats, vm.runtime_version()) {
                Ok(NumValue::Float(f)) => ok(Value::double(f)),
                Ok(NumValue::Int(i)) => ok(Value::int(i)),
                Ok(NumValue::Big(b)) => ok(crate::expr::big_value(&b)),
                Err(e) => math_func_err(e, vm.runtime_version()),
            }
        }
    }
}

/// Whether `v` is already an *integer* object — the operand class C's
/// `Tcl_GetNumberFromObj` reports as `TCL_NUMBER_INT` or `TCL_NUMBER_BIG`.
/// A double (even an integral one such as `4.0`) is not: C converts it, so it
/// has no integer object to hand back.
fn is_integer_value(v: &Value) -> bool {
    v.as_int().is_ok()
        || matches!(
            number::parse_whole(v.to_str().trim()),
            Some(Number::Int(_) | Number::Big { .. })
        )
}

/// The object-preserving integer path shared by `int`, `wide`, and `entier`
/// (#1936), the same seam `runtime/rust`'s `cmd_mathfunc` takes.
///
/// C's `ExprEntierFunc` hands an already-integral operand **back as the same
/// object**, so the result keeps the operand's own string rep:
/// `::tcl::mathfunc::entier 0x10` is `0x10`, not `16` (tclsh 8.5-9.1). Routing
/// it through the shared numeric dispatch instead rebuilds a canonical decimal
/// and loses that rep. Which of the three preserves and which windows is not
/// decided here: it is
/// [`tcl_syntax::expr::mathfunc::integer_conversion`], the one owner both
/// engines read, over the release's [`IntWidth`] axis. A windowing conversion
/// has to build a new integer, so only the unbounded one can preserve the
/// object.
///
/// `None` falls through to [`shared_math`]: a float operand (which C genuinely
/// converts, and whose exact float-to-bignum truncation lives in the shared
/// seam), a non-number (whose refusal wording is the shared seam's), and any
/// wrong argument count (whose arity error is too).
///
/// `expr` itself is unaffected: it coerces its result to numeric, so
/// `expr {entier($h)}` stays `16` for `$h` of `0x10` exactly as C Tcl does —
/// the preservation is visible only through the command form.
fn m_integer_conversion(
    name: &str,
    args: &[Value],
    int_width: IntWidth,
) -> Option<Completion<Value>> {
    // The classification and its release axis belong to the shared expr owner,
    // not to this consumer: `runtime/rust`'s `cmd_mathfunc` reads the same
    // function, so a change to the policy cannot leave the two engines
    // disagreeing.
    let windows = match tcl_syntax::expr::mathfunc::integer_conversion(name, int_width)? {
        tcl_syntax::expr::mathfunc::IntegerConversion::Window => true,
        tcl_syntax::expr::mathfunc::IntegerConversion::Preserve => false,
    };
    let [x] = args else { return None };
    if !is_integer_value(x) {
        return None;
    }
    Some(if windows {
        match x.as_wide() {
            Ok(w) => ok(Value::int(w)),
            // Unreachable: `as_wide` narrows every integer literal, including
            // one past `i128`. Deferring keeps the shared seam's wording
            // rather than inventing a second one here.
            Err(_) => return None,
        }
    } else {
        ok(x.clone())
    })
}

pub(crate) fn register(vm: &mut Vm) {
    // `::tcl::mathfunc` is a real namespace in C Tcl, so a user
    // `proc tcl::mathfunc::square {x} {…}` (TIP 232's custom-function
    // mechanism) must find it existing — declare it alongside the builtin
    // registrations (which only create flat command-table keys).
    vm.declare_namespace("tcl::mathfunc");
    // Derived from `tcl_syntax::expr::mathfunc::all()` rather than a
    // hand-typed list, exactly as `runtime/rust/src/cmd_mathfunc.rs` does
    // A hand-typed list would risk going stale, as it did for
    // the whole TIP 745 (Tcl 9.1) C99 batch — 21 functions the shared
    // dispatch table already implemented but that were never registered as
    // commands, so `expr {cbrt(27)}` was an error under a 9.1 pin.
    //
    // Every name is registered at every pin; per-release availability is the
    // command surface's job, and `RuntimeExprSurface`'s math-function gate
    // already runs inside `builtin_command_visible_for_surface`, so a
    // 9.1-only function is simply invisible under an 8.6 pin.
    for spec in tcl_syntax::expr::mathfunc::all() {
        vm.register(&format!("tcl::mathfunc::{}", spec.name), m_mathfunc);
    }
    // `fpclassify` is a top-level command, not a math function.
    vm.register("fpclassify", cmd_fpclassify);
}

fn one<'a>(args: &'a [Value], name: &str) -> Result<&'a Value, Completion<Value>> {
    match args {
        [x] => Ok(x),
        _ => Err(arity_err(name, args.is_empty())),
    }
}

/// A math function called with the wrong number of arguments, worded for
/// the release (`too few`/`not enough`), with `TCL WRONGARGS` from 8.6.
fn arity_err(name: &str, short: bool) -> Completion<Value> {
    let words = if short {
        tcl_syntax::expr::errors::ambient_release().math_arity_shortfall()
    } else {
        "too many arguments"
    };
    err_with_code(
        format!("{words} for math function \"{name}\""),
        "TCL WRONGARGS",
    )
}

fn m_abs(args: &[Value]) -> Completion<Value> {
    let x = match one(args, "abs") {
        Ok(v) => v,
        Err(c) => return c,
    };
    if read_number(x)
        .is_some_and(|n| tcl_syntax::expr::mathfunc::abs_returns_operand(&n, &x.to_str()))
    {
        return ok(x.clone());
    }
    if let Ok(n) = x.as_int() {
        return ok(crate::expr::int_value(i128::from(n).abs()));
    }
    if let Some(b) = x.as_i128()
        && b != i128::MIN
    {
        return ok(crate::expr::int_value(b.abs()));
    }
    if let Some(b) = crate::expr::value_as_bigint(x) {
        return ok(crate::expr::big_value(&b.abs()));
    }
    match num_or_nan(x) {
        Ok(f) if f.is_nan() => num_err(tcl_syntax::expr::errors::NAN_MESSAGE.to_string()),
        Ok(f) => ok(Value::double(f.abs())),
        Err(_) => {
            let (message, code) = tcl_syntax::expr::mathfunc::non_numeric_argument_error(
                "abs",
                &x.to_str(),
                tcl_syntax::expr::errors::ambient_release(),
            );
            err_with_code(message, code)
        }
    }
}

fn m_double(args: &[Value]) -> Completion<Value> {
    let x = match one(args, "double") {
        Ok(v) => v,
        Err(c) => return c,
    };
    match x.as_double() {
        Ok(f) if f.is_nan() => num_err(tcl_syntax::expr::errors::NAN_MESSAGE.to_string()),
        Ok(f) => ok(Value::double(f)),
        Err(e) => {
            if let Some(b) = crate::expr::value_as_bigint(x) {
                return ok(Value::double(crate::expr::big_to_f64(&b)));
            }
            if matches!(
                number::parse_whole(x.to_str().trim()),
                Some(Number::Nan { .. })
            ) {
                return num_err(tcl_syntax::expr::errors::NAN_MESSAGE.to_string());
            }
            err_with_code(e.message, VALUE_NUMBER_CODE)
        }
    }
}

fn m_bool(args: &[Value]) -> Completion<Value> {
    let x = match one(args, "bool") {
        Ok(v) => v,
        Err(c) => return c,
    };
    match x.as_bool() {
        Ok(b) => ok(Value::bool(b)),
        Err(e) => err_with_code(
            e.message,
            e.error_code.as_deref().unwrap_or(VALUE_NUMBER_CODE),
        ),
    }
}

/// `srand(seed)` — reseed the `expr rand()` generator and return its first draw.
/// C (`ExprSrandFunc`) coerces the argument to a wide integer (falling back to
/// truncating a double), installs it as the seed, then tail-calls `rand()`; so
/// `srand` is deterministic and itself yields a number in `[0, 1)`.
fn m_srand(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if let Err(refused) = vm.confine_generator("srand") {
        return refused;
    }
    let x = match one(args, "srand") {
        Ok(v) => v,
        Err(c) => return c,
    };
    // C reads the operand with `TclGetWideBitsFromObj`: an **integer** of any
    // width, folded to its low 64 bits (`srand(2**64+7)` seeds as `7`). A
    // double is refused, not truncated — tclsh8.6.16 says `expected integer
    // but got "1.5"` (`-errorcode TCL VALUE INTEGER`, or `TCL VALUE NUMBER`
    // for a non-number), and tclsh9.0.4 raises with an *empty* message
    // because C passes a NULL interp to the conversion there. Both engines
    // use 8.6's wording so they agree with each other; 9.0's
    // empty-message quirk is not reproduced here.
    let Ok(seed) = x.as_wide() else {
        if !vm.runtime_version().srand_reports_conversion_error() {
            return err("");
        }
        return err_with_code(
            format!("expected integer but got \"{}\"", x.to_str()),
            if x.as_double().is_ok() {
                "TCL VALUE INTEGER"
            } else {
                "TCL VALUE NUMBER"
            },
        );
    };
    vm.rand_seed_set(seed);
    ok(Value::double(vm.rand_next()))
}

/// `rand()` — the next draw from the Park–Miller minimal-standard generator, a
/// `double` in `[0, 1)`. Takes no arguments.
fn m_rand(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if let Err(refused) = vm.confine_generator("rand") {
        return refused;
    }
    if !args.is_empty() {
        return arity_err("rand", false);
    }
    ok(Value::double(vm.rand_next()))
}
