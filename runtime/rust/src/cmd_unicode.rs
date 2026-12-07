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

//! Tcl 9.1 Unicode command adapters.

use tcl_cmd_core::unicode::{self, GraphemeCall};
use tcl_syntax::value::ValueOps;

use crate::interp::{obj_bytes, Code, Interp};
use crate::obj::{self, TclObj};

pub(crate) fn install(interp: &mut Interp) {
    interp.register_builtin(b"unicode", cmd_unicode);
    interp.register_builtin(b"::tcl::unsupported::grapheme", cmd_grapheme);
}

fn cmd_unicode(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let name = interp.as_str(&argv[0]);
    let word = argv.get(1).map(|word| interp.as_str(word));
    let sub = match unicode::select(&name, unicode::NORMALISATION_SUBCOMMANDS, word.as_deref()) {
        Ok(sub) => sub,
        Err(error) => return interp.report_cmd_error(error),
    };
    let command = format!("{name} {sub}");
    match unicode::normalise(interp, &command, sub, &argv[2..]) {
        Ok(value) => {
            interp.set_result(value);
            Code::Ok
        }
        Err(error) => interp.report_cmd_error(error),
    }
}

fn cmd_grapheme(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let name = interp.as_str(&argv[0]);
    let word = argv.get(1).map(|word| interp.as_str(word));
    let sub = match unicode::select(&name, unicode::GRAPHEME_SUBCOMMANDS, word.as_deref()) {
        Ok(sub) => sub,
        Err(error) => return interp.report_cmd_error(error),
    };
    let command = format!("{name} {sub}");
    let value = match unicode::grapheme(interp, &command, sub, &argv[2..]) {
        Ok(GraphemeCall::Value(value)) => value,
        Ok(GraphemeCall::Cursor {
            text,
            variable,
            forwards,
        }) => {
            let name = obj_bytes(variable);
            let (base, key) = crate::frame::split_array_ref(&name);
            let cursor = interp
                .read_for_update(&base, key.as_deref())
                .map(|value| interp.as_str(&value));
            match unicode::step(interp, &text, cursor.as_deref(), forwards) {
                Ok((value, index)) => {
                    let index = interp.new_int(index);
                    // SAFETY: Keep the fresh index alive through variable traces.
                    unsafe { obj::incr_ref_count(index) };
                    // Tcl returns the grapheme even when the cursor store fails.
                    let _ = match key {
                        Some(key) => interp.var_set_elem(&base, &key, index),
                        None => interp.var_set(&base, index),
                    };
                    // SAFETY: Release our reference. A successful store took its own.
                    unsafe { obj::decr_ref_count(index) };
                    value
                }
                Err(error) => return interp.report_cmd_error(error),
            }
        }
        Err(error) => return interp.report_cmd_error(error),
    };
    interp.set_result(value);
    Code::Ok
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_dialect::TclVersion;

    #[test]
    fn unicode_and_grapheme_commands_follow_tcl91() {
        let mut interp = Interp::new();
        interp.set_runtime_version(TclVersion::V9_0);
        let commands = b"list [info commands unicode] [info commands ::tcl::unsupported::grapheme]";
        assert_eq!(interp.eval_str(commands), Code::Ok);
        assert_eq!(interp.result_bytes(), b"{} {}");

        interp.set_runtime_version(TclVersion::V9_1);
        assert_eq!(interp.eval_str(commands), Code::Ok);
        assert_eq!(
            interp.result_bytes(),
            b"unicode ::tcl::unsupported::grapheme"
        );
        let script = br"
            interp alias {} gr {} ::tcl::unsupported::grapheme
            set s e\u0301\U1F1EB\U1F1F7x
            set cursors(prev) end
            set bad [catch {unicode tonfc \uD800} msg opts]
            list [unicode tonfc e\u0301] [unicode tonfd \u00E9] \
                [unicode tonfkc \uFF21] [unicode tonfkd \uFB03] \
                [unicode tonfc -p replace \uD800] $bad $msg [dict get $opts -errorcode] \
                [gr len $s] [gr index $s end-1] [gr offset $s 1] \
                [gr range $s -2 1] [gr reverse $s] [gr split $s] \
                [gr next $s cursors(next)] $cursors(next) \
                [gr prev $s cursors(prev)] $cursors(prev) [gr length a\u094D\u0915]
        ";
        assert_eq!(
            interp.eval_str(script),
            Code::Ok,
            "{:?}",
            interp.result_bytes()
        );
        assert_eq!(
            interp.result_bytes(),
            "é e\u{301} A ffi � 1 {unexpected character at index 0: 'U+00D800'} {TCL ENCODING ILLEGALSEQUENCE 0} 3 🇫🇷 2 e\u{301}🇫🇷 x🇫🇷e\u{301} {e\u{301} 🇫🇷 x} e\u{301} 2 x 4 1".as_bytes()
        );
    }
}
