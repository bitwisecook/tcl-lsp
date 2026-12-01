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
//! `return` option handling, through the public command and script entries.

mod tests {
    use crate::prelude::*;

    /// `return -options` keeps a custom option whose key holds arbitrary
    /// bytes, with its value, in the options it returns.
    #[test]
    fn original_options_keep_custom_byte_key_and_value_identity() {
        crate::install_surfaces();
        let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl9.0"));
        let key = Value::new_native_string_bytes(b"-custom\xff\0tail".as_slice());
        let value = Value::list(vec![Value::string("VALUE")]);
        let options = Value::list(vec![
            Value::string("-level"),
            Value::int(0),
            key.clone(),
            value.clone(),
        ]);
        let result = crate::fixture::call(
            &mut vm,
            "return",
            &[Value::string("-options"), options, Value::string("RESULT")],
        );
        assert_eq!(result.code, Code::Ok);
        let pairs = result.options.as_list().unwrap();
        let index = pairs
            .iter()
            .position(|item| item.string_bytes().as_ref() == b"-custom\xff\0tail")
            .unwrap();
        assert_eq!(pairs[index + 1].string_bytes().as_ref(), b"VALUE");
    }

    /// An options word that is not a dictionary fails with tclsh 9.0's
    /// message and error code, compiled in a procedure or at the top level.
    #[test]
    fn opcode_dictionary_ingestion_uses_checked_internal_purpose() {
        crate::install_surfaces();
        let mut vm = crate::fixture::interpreter(tcl_vm::test_support::profile("tcl9.0"));
        let result = crate::fixture::eval(
            &mut vm,
            r#"proc p {} {set o "\{"; return -options $o RESULT}
list [list [catch p m o] $m [dict get $o -errorcode]] \
    [list [catch {return -options "\{" RESULT} m o] $m [dict get $o -errorcode]]"#,
        );
        assert_eq!(result.code, Code::Ok, "{:?}", result.result);
        let row = r#"1 expected\ dict\ but\ got\ \"\{\" {TCL RESULT ILLEGAL_OPTIONS}"#;
        assert_eq!(
            result.result.to_str().as_ref(),
            format!("{{{row}}} {{{row}}}")
        );
    }
}
mod original_checked_return_tests_unit;
