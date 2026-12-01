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

//! `cmd_regexp::original_object_tests`, through the VM's public API.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;
use std::{cell::RefCell, rc::Rc};
use tcl_runtime_api::native_variable_trace::{
    NativeVariableObserver, NativeVariableTraceAccess, NativeVariableTraceOperation,
};

fn actual(environment: &str) -> Vm {
    let profile = tcl_registry::model::ingress::resolve_environment(environment).unit_profile();
    crate::fixture::core(profile)
}

#[test]
fn native_regexp_ranges_preserve_selected_original_units_and_storage() {
    crate::install_surfaces();
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for input in [b"a".as_slice(), b"\xff", b"\xc0\x80", b"\xf0\x9f\x98\x80"] {
            let mut vm = actual(environment);
            let args = [
                Value::new_native_string_bytes(input),
                Value::new_native_string_bytes(input),
                Value::new_native_string_bytes(b"m".as_slice()),
            ];
            assert_eq!(
                crate::fixture::call(&mut vm, "regexp", &args).code,
                Code::Ok,
                "{environment}/{input:?}"
            );
            let result = vm.get_var("m").unwrap();
            let older = matches!(environment, "tcl8.4" | "tcl8.5");
            assert_eq!(
                result.resident_string_bytes().is_some(),
                older && input != b"\xc0\x80",
                "{environment}/{input:?}"
            );
            let expected = if input == b"\xff" && !older {
                b"\xc3\xbf".as_slice()
            } else if input == b"\xf0\x9f\x98\x80" && environment == "tcl8.6" {
                b"\xed\xa0\xbd\xed\xb8\x80".as_slice()
            } else {
                input
            };
            assert_eq!(
                vm.native_name_operand_bytes(&result).unwrap().as_ref(),
                expected,
                "{environment}/{input:?}"
            );
        }
    }
}

struct RecordWrites {
    rows: Rc<RefCell<Vec<Vec<u8>>>>,
    fail_second: bool,
}
impl NativeVariableObserver<Vm> for RecordWrites {
    type Error = tcl_cmd_core::CmdError;
    fn observe(
        &self,
        vm: &mut Vm,
        access: NativeVariableTraceAccess<'_>,
    ) -> Result<(), Self::Error> {
        let value = vm.get_var_bytes(access.name1).expect("reached write cell");
        self.rows.borrow_mut().push(
            vm.native_name_operand_bytes(&value)
                .expect("original callback value getter")
                .to_vec(),
        );
        if self.fail_second && self.rows.borrow().len() == 2 {
            Err(tcl_cmd_core::CmdError::new("STOP"))
        } else {
            Ok(())
        }
    }
}

#[test]
fn original_regexp_each_match_and_first_failure_match_native_controls() {
    crate::install_surfaces();
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for fail_second in [false, true] {
            // The C84 scripted failure completion aborts natively. Its
            // successful callback sequence is a separate valid control.
            if environment == "tcl8.4" && fail_second {
                continue;
            }
            let mut vm = actual(environment);
            let name = Value::new_native_string_bytes(b"m".as_slice());
            let rows = Rc::new(RefCell::new(Vec::new()));
            vm.add_native_variable_observer(
                &name,
                &[NativeVariableTraceOperation::Write],
                Rc::new(RecordWrites {
                    rows: Rc::clone(&rows),
                    fail_second,
                }),
            )
            .unwrap();
            let args = [b"-all".as_slice(), b"(.)", b"abc", b"m", b"s"]
                .map(Value::new_native_string_bytes);
            let outcome = crate::fixture::call(&mut vm, "regexp", &args);
            if fail_second {
                assert_eq!(outcome.code, Code::Error, "{environment}");
                assert_eq!(&*rows.borrow(), &[b"a".to_vec(), b"b".to_vec()]);
                assert_eq!(vm.get_var("s").unwrap().string_bytes().as_ref(), b"a");
                let expected = if environment == "tcl8.5" {
                    b"couldn't set variable \"m\"".as_slice()
                } else {
                    b"can't set \"m\": STOP"
                };
                assert_eq!(
                    outcome.result.string_bytes().as_ref(),
                    expected,
                    "{environment}"
                );
            } else {
                assert_eq!(outcome.code, Code::Ok, "{environment}");
                assert_eq!(
                    &*rows.borrow(),
                    &[b"a".to_vec(), b"b".to_vec(), b"c".to_vec()]
                );
                assert_eq!(vm.get_var("s").unwrap().string_bytes().as_ref(), b"c");
                assert_eq!(outcome.result.string_bytes().as_ref(), b"3");
            }
        }
    }
}
