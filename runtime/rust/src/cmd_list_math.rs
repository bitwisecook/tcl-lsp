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

//! `fpclassify` and Tcl 9.1's standalone numeric commands, over the shared
//! command core.

use tcl_cmd_core::list_math::{classify, Command};
use tcl_syntax::expr::mathfunc::NumValue;

use crate::bignum;
use crate::interp::{obj_bytes, Code, Interp};
use crate::obj::TclObj;

pub fn install(interp: &mut Interp) {
    interp.register_stock_builtin(b"fpclassify", fpclassify);
    interp.register_stock_builtin(b"divmod", |i, args| list_math(i, args, Command::Divmod));
    interp.register_stock_builtin(b"frexp", |i, args| list_math(i, args, Command::Frexp));
    interp.register_stock_builtin(b"modf", |i, args| list_math(i, args, Command::Modf));
    interp.register_stock_builtin(b"remquo", |i, args| list_math(i, args, Command::Remquo));
}

fn list_math(interp: &mut Interp, argv: &[*mut TclObj], command: Command) -> Code {
    let read = |&obj: &*mut TclObj| read_number(obj);
    let text = |&obj: &*mut TclObj| String::from_utf8_lossy(&obj_bytes(obj)).into_owned();
    match command.eval(&argv[1..], read, text) {
        Ok(pair) => {
            interp.set_result(crate::list::new_list_obj(
                &pair.map(bignum::math_num_to_obj),
            ));
            Code::Ok
        }
        Err(error) => interp.report_cmd_error(error),
    }
}

fn read_number(obj: *mut TclObj) -> Option<NumValue<bignum::TowerMp>> {
    bignum::as_math_num(obj)
        .or_else(|| bignum::is_nan_operand(obj).then_some(NumValue::Float(f64::NAN)))
}

fn fpclassify(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let [_, value] = argv else {
        return interp.wrong_args(b"fpclassify floatValue");
    };
    let Some(number) = read_number(*value) else {
        let mut message = b"expected number but got \"".to_vec();
        message.extend_from_slice(&obj_bytes(*value));
        message.push(b'"');
        return interp.error_with_code(&message, b"TCL VALUE NUMBER");
    };
    interp.set_result_bytes(classify(number.as_f64()).as_bytes());
    Code::Ok
}
