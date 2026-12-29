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

//! `scan` — parse a string under a format (the `sscanf` analogue). The matching
//! engine is shared (`tcl_cmd_core::scan`); this is the runtime's thin adapter:
//! it reads argv as code points, calls [`scan_text`], then either assigns the
//! scanned values to `varName`s (returning their count, `-1` on an underflow) or, with no vars, collects them into a list (*inline*
//! mode).

use tcl_cmd_core::scan::{scan_text, Scanned};
use tcl_dialect::TclVersion;

use crate::interp::{drop_fresh, obj_bytes, Code, Interp};
use crate::obj::{new_double_obj, new_string_bytes, new_wide_int_obj, TclObj};

/// Register `scan`.
pub fn install(interp: &mut Interp) {
    interp.register_builtin(b"scan", scan_cmd);
}

#[cfg(have_tommath)]
use crate::bignum::from_big_digits as big_obj;

/// Without big integers, the number's decimal text, or its digits past 128 bits.
#[cfg(not(have_tommath))]
fn big_obj(negative: bool, radix: tcl_syntax::number::Radix, digits: &str) -> *mut TclObj {
    let magnitude = u128::from_str_radix(digits, radix as u32)
        .map_or_else(|_| digits.to_owned(), |value| value.to_string());
    let sign = if negative { "-" } else { "" };
    new_string_bytes(format!("{sign}{magnitude}").as_bytes())
}

/// Build the runtime object for a scanned value: `%d`→wide int, `%f`→double,
/// `%s`/`%[`→string. Returned fresh (rc-0); the caller adopts it.
fn scanned_obj(v: &Scanned) -> *mut TclObj {
    match v {
        Scanned::Int(n) => new_wide_int_obj(*n),
        Scanned::Big {
            negative,
            radix,
            digits,
        } => big_obj(*negative, *radix, digits),
        Scanned::Double(d) => new_double_obj(*d),
        Scanned::Str(s) => new_string_bytes(s.as_bytes()),
    }
}

fn scan_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 3 {
        return interp.wrong_args(b"scan string format ?varName ...?");
    }
    let input = tcl_syntax::text::TclText::from_bytes(obj_bytes(argv[1]));
    let fmt: Vec<char> = String::from_utf8_lossy(&obj_bytes(argv[2]))
        .chars()
        .collect();
    let vars = &argv[3..];
    let release = interp.runtime_version();
    let outcome = match scan_text(&input, &fmt, vars.len(), release) {
        Ok(outcome) => outcome,
        Err(error) => return interp.report_cmd_error(error),
    };

    if vars.is_empty() {
        if outcome.underflow {
            interp.set_result_bytes(b"");
            return Code::Ok;
        }
        let objs: Vec<*mut TclObj> = outcome
            .values
            .iter()
            .map(|v| {
                v.as_ref()
                    .map_or_else(|| new_string_bytes(b""), scanned_obj)
            })
            .collect();
        interp.set_result(crate::list::new_list_obj(&objs));
        return Code::Ok;
    }
    if outcome.underflow {
        interp.set_result(new_wide_int_obj(-1));
        return Code::Ok;
    }
    // Every value is stored, whatever becomes of the ones before it. 8.4 and
    // 8.5 name each variable that refused, and 8.6 keeps the first error.
    let mut assigned = 0;
    let mut refused = Vec::new();
    let mut failure = None;
    for (v, &var) in outcome.values.iter().zip(vars) {
        let Some(value) = v else { continue };
        assigned += 1;
        let name = obj_bytes(var);
        // `arr(a)` writes the array *element*, by the same routing `set` uses.
        let (base, elem) = crate::frame::split_array_ref(&name);
        let o = scanned_obj(value);
        let stored = match &elem {
            Some(k) => interp.var_set_elem(&base, k, o),
            None => interp.var_set(&base, o),
        };
        if let Err(e) = stored {
            drop_fresh(o);
            refused.extend_from_slice(b"couldn't set variable \"");
            refused.extend_from_slice(&name);
            refused.push(b'"');
            failure.get_or_insert((name, e));
        }
    }
    match failure {
        None => {
            interp.set_result(new_wide_int_obj(assigned));
            Code::Ok
        }
        Some(_) if release < TclVersion::V8_6 => interp.set_error(&refused),
        Some((name, e)) => crate::builtins::var_error(interp, &name, e),
    }
}

#[cfg(test)]
mod tests {
    use crate::counters;
    use crate::interp::{Code, Interp};

    fn leak_free(body: impl FnOnce(&mut Interp)) {
        counters::reset();
        {
            let mut interp = Interp::new();
            body(&mut interp);
        }
        assert_eq!(
            counters::finalize(),
            0,
            "residual: {} objs, {} bufs",
            counters::live_objs(),
            counters::live_bufs()
        );
        assert_eq!(counters::double_free_count(), 0);
    }
    fn ok(i: &mut Interp, src: &[u8]) -> Vec<u8> {
        assert_eq!(
            i.eval_str(src),
            Code::Ok,
            "eval {:?} -> {:?}",
            String::from_utf8_lossy(src),
            String::from_utf8_lossy(&i.result_bytes())
        );
        i.result_bytes()
    }

    #[test]
    fn indexed_tcl86_units_survive_list_and_string_operations() {
        leak_free(|i| {
            i.set_runtime_version(tcl_dialect::TclVersion::V8_6);
            let script = r"
                set emoji 😀
                set hi [string index $emoji 0]
                set lo [string index $emoji end]
                set serialized [format %s [list $hi $lo]]
                list [scan [lindex $serialized 0] %c] [scan [lindex $serialized 1] %c] \
                     [string length $hi] [llength [split $emoji {}]] \
                     [string equal [join [list $hi $lo] {}] $emoji] \
                     [binary encode hex [encoding convertto utf-8 $hi]]
            ";
            assert_eq!(ok(i, script.as_bytes()), b"55357 56832 1 1 1 eda0bd");
        });
    }

    #[test]
    fn scan_basic_conversions() {
        leak_free(|i| {
            assert_eq!(ok(i, b"scan {42 abc} {%d %s} a b"), b"2");
            assert_eq!(ok(i, b"set a"), b"42");
            assert_eq!(ok(i, b"set b"), b"abc");
            assert_eq!(ok(i, b"scan 0xff %x v"), b"1");
            assert_eq!(ok(i, b"set v"), b"255");
            assert_eq!(ok(i, b"scan Z %c c"), b"1");
            assert_eq!(ok(i, b"set c"), b"90");
            // inline mode returns the values as a list.
            assert_eq!(ok(i, b"scan {12 34} {%d %d}"), b"12 34");
            // scanset.
            assert_eq!(ok(i, b"scan hello123 {%[a-z]} w"), b"1");
            assert_eq!(ok(i, b"set w"), b"hello");
            // EOF before any conversion → -1.
            assert_eq!(ok(i, b"scan {} %d x"), b"-1");
            i.eval_str(b"unset -nocomplain a b c v w x");
        });
    }
}
