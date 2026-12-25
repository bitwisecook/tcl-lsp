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

//! The standalone numeric commands: `fpclassify` (9.0) and 9.1's `divmod`,
//! `frexp`, `modf` and `remquo`, which return pairs.

use tcl_syntax::expr::mathfunc::NumValue;
use tcl_syntax::list::describe_bad_value;
use tcl_syntax::number_tower::{BigIntOps, int_div, int_mod};

use crate::CmdError;

#[derive(Clone, Copy)]
pub enum Command {
    Divmod,
    Frexp,
    Modf,
    Remquo,
}

impl Command {
    /// Read the operands in Tcl's order and return the two numeric elements.
    /// The runtimes supply their own typed-number reader and bignum backend.
    pub fn eval<V, B: BigIntOps>(
        self,
        args: &[V],
        read: impl Fn(&V) -> Option<NumValue<B>>,
        text: impl Fn(&V) -> String,
    ) -> Result<[NumValue<B>; 2], CmdError> {
        use NumValue::{Big, Float, Int};

        let number = |arg: &V, expected| {
            read(arg).ok_or_else(|| {
                let description = describe_bad_value(&text(arg));
                CmdError::with_error_code(
                    format!("expected {expected} but got {description}"),
                    "TCL VALUE NUMBER",
                )
            })
        };
        let integer = |arg, role| match number(arg, "number")? {
            Int(i) => Ok(B::from_i64(i)),
            Big(i) => Ok(i),
            Float(_) => Err(CmdError::with_error_code(
                format!("{role} must be an integer"),
                "TCL VALUE INTEGER",
            )),
        };
        let double = |arg| {
            let value = number(arg, "floating-point number")?.as_f64();
            if value.is_nan() {
                return Err(CmdError::with_error_code(
                    "floating point value is Not a Number",
                    "TCL VALUE DOUBLE NAN",
                ));
            }
            Ok(value)
        };

        match (self, args) {
            (Self::Divmod, [dividend, divisor]) => {
                let x = integer(dividend, "dividend")?;
                let y = integer(divisor, "divisor")?;
                let quotient = int_div(&x, &y).ok_or_else(|| {
                    use tcl_syntax::expr::errors::{DIVZERO_CODE, DIVZERO_MESSAGE};
                    CmdError::with_error_code(DIVZERO_MESSAGE, DIVZERO_CODE)
                })?;
                let remainder = int_mod(&x, &y).expect("division checked the divisor");
                Ok([Big(quotient), Big(remainder)])
            }
            (Self::Frexp, [value]) => {
                let (fraction, exponent) = libm::frexp(double(value)?);
                Ok([Float(fraction), Int(i64::from(exponent))])
            }
            (Self::Modf, [value]) => {
                let (fraction, whole) = libm::modf(double(value)?);
                Ok([Float(whole), Float(fraction)])
            }
            (Self::Remquo, [dividend, divisor]) => {
                let (remainder, quotient) = remquo(double(dividend)?, double(divisor)?);
                Ok([Float(remainder), Int(i64::from(quotient))])
            }
            _ => Err(CmdError::wrong_args(match self {
                Self::Divmod => "divmod dividend divisor",
                Self::Frexp => "frexp floatValue",
                Self::Modf => "modf floatValue",
                Self::Remquo => "remquo dividend divisor",
            })),
        }
    }
}

/// The class `fpclassify` names (`FloatClassifyObjCmd`).
#[must_use]
pub fn classify(value: f64) -> &'static str {
    match value.classify() {
        std::num::FpCategory::Nan => "nan",
        std::num::FpCategory::Infinite => "infinite",
        std::num::FpCategory::Zero => "zero",
        std::num::FpCategory::Subnormal => "subnormal",
        std::num::FpCategory::Normal => "normal",
    }
}

fn remquo(x: f64, y: f64) -> (f64, i32) {
    if !x.is_finite() || y == 0.0 {
        // C leaves the quotient unspecified in these domain cases.
        return (-f64::NAN, 0);
    }
    // Reduce by full octants first. This matches glibc's quotient window,
    // including the signed 8 when rounding across an octant boundary.
    let octant_period = 8.0 * y.abs();
    let x = if octant_period.is_finite() {
        libm::fmod(x, octant_period)
    } else {
        x
    };
    libm::remquo(x, y)
}
