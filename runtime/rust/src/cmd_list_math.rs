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

//! Tcl 9.1's standalone numeric commands, over the shared command core.

use tcl_cmd_core::list_math::Command;
use tcl_syntax::expr::mathfunc::NumValue;

use crate::bignum;
use crate::interp::{obj_bytes, Code, Interp};
use crate::obj::TclObj;

pub fn install(interp: &mut Interp) {
    interp.register_builtin(b"divmod", |i, args| list_math(i, args, Command::Divmod));
    interp.register_builtin(b"frexp", |i, args| list_math(i, args, Command::Frexp));
    interp.register_builtin(b"modf", |i, args| list_math(i, args, Command::Modf));
    interp.register_builtin(b"remquo", |i, args| list_math(i, args, Command::Remquo));
}

fn list_math(interp: &mut Interp, argv: &[*mut TclObj], command: Command) -> Code {
    let read = |&obj: &*mut TclObj| {
        bignum::as_math_num(obj)
            .or_else(|| bignum::is_nan_operand(obj).then_some(NumValue::Float(f64::NAN)))
    };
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

#[cfg(test)]
mod tests {
    use crate::counters;
    use crate::interp::{Code, Interp};
    use tcl_dialect::TclVersion;

    #[test]
    fn list_math_commands_follow_the_release() {
        counters::reset();
        {
            let mut interp = Interp::new();
            interp.set_runtime_version(TclVersion::V9_0);
            assert_eq!(interp.eval_str(b"frexp 8"), Code::Error);
            assert_eq!(interp.result_bytes(), b"invalid command name \"frexp\"");
            interp.set_runtime_version(TclVersion::V9_1);

            for (script, result) in [
                ("divmod -57 10", "-6 3"),
                ("divmod -6 3", "-2 0"),
                ("divmod -9223372036854775808 -1", "9223372036854775808 0"),
                ("divmod 100000000000000000000 3", "33333333333333333333 1"),
                ("frexp -8", "-0.5 4"),
                ("frexp -0.0", "-0.0 0"),
                ("modf -1.25", "-1.0 -0.25"),
                ("modf -Inf", "-Inf -0.0"),
                ("remquo -3 2", "1.0 -2"),
                ("remquo 8 1", "0.0 0"),
                ("remquo 7.75 1", "-0.25 8"),
                ("remquo 3 Inf", "3.0 0"),
                (
                    "catch {divmod 1 0} msg opts; dict get $opts -errorcode",
                    "ARITH DIVZERO {divide by zero}",
                ),
                (
                    "catch {frexp NaN} msg opts; dict get $opts -errorcode",
                    "TCL VALUE DOUBLE NAN",
                ),
            ] {
                assert_eq!(interp.eval_str(script.as_bytes()), Code::Ok, "{script}");
                assert_eq!(interp.result_bytes(), result.as_bytes(), "{script}");
            }
        }
        assert_eq!(counters::finalize(), 0, "leak");
        assert_eq!(counters::double_free_count(), 0);
    }
}
