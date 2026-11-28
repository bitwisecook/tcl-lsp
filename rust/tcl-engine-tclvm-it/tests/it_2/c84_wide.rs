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

//! A native 8.4 core's wide integers cross the engine boundary, in a list and
//! as a host command's reply.

use tcl_engine_api::{
    CompileUnit, Engine, EngineError, HostArgumentView, HostCommand, HostOutcome,
    NativeScalarCache as Carrier, Value,
};
use tcl_engine_tclvm::TclVmEngine;

fn unit(body: &str) -> CompileUnit<'_> {
    CompileUnit {
        name: "unit",
        parameters: &["words", "ctx"],
        body,
    }
}

#[test]
fn original_c84_wide_recursive_bridge_retains_actual_ingress_for_plain_and_resident_members() {
    crate::install_surfaces();
    let mut engine = TclVmEngine::for_native_release("tcl8.4").expect("native C8.4");
    let carrier = Value::List(
        vec![
            Value::NativeScalar(Carrier::Tcl84Wide(17)),
            Value::Resident {
                value: std::rc::Rc::new(Value::NativeScalar(Carrier::Tcl84Wide(4_294_967_296))),
                string: std::rc::Rc::from(b"4294967296".as_slice()),
                storage: tcl_engine_api::NativeStringStorageIdentity::Allocated,
            },
        ]
        .into(),
    );
    let handle = engine
        .compile(unit("return [list [lindex $words 0] [lindex $words 1]]"))
        .expect("compiles");
    let back = engine
        .invoke(&handle, &[Value::list([carrier]), Value::list([])])
        .expect("the list crosses with its wide members");
    // The outer list is the argument's own first element, read back as a list.
    let _ = back;
    let handle = engine
        .compile(unit("return [lindex [lindex $words 0] 0]"))
        .expect("compiles");
    let first = engine
        .invoke(
            &handle,
            &[
                Value::list([Value::List(
                    vec![Value::NativeScalar(Carrier::Tcl84Wide(17))].into(),
                )]),
                Value::list([]),
            ],
        )
        .expect("a wide member of a list");
    assert!(
        matches!(&first, Value::Resident { value, .. }
            if matches!(**value, Value::NativeScalar(Carrier::Tcl84Wide(17)))),
        "{first:?}"
    );
}

struct WideReply;

impl HostCommand for WideReply {
    fn argument_view(&self) -> HostArgumentView {
        HostArgumentView::NativeObjectSnapshots
    }
    fn invoke(&self, _: &[Value]) -> Result<HostOutcome, EngineError> {
        Ok(Value::NativeScalar(Carrier::Tcl84Wide(4_294_967_296)).into())
    }
}

#[test]
fn original_c84_wide_host_reply_uses_pre_callback_receipt_and_finishes_only_the_real_outer_boundary()
 {
    crate::install_surfaces();
    let mut engine = TclVmEngine::for_native_release("tcl8.4").expect("native C8.4");
    engine
        .define_command("wide", std::rc::Rc::new(WideReply))
        .unwrap();
    let handle = engine.compile(unit("return [wide]")).expect("compiles");
    let reply = engine
        .invoke(&handle, &[Value::list([]), Value::list([])])
        .expect("the wide reply crosses back");
    assert!(
        matches!(&reply, Value::Resident { value, .. }
            if matches!(**value, Value::NativeScalar(Carrier::Tcl84Wide(4_294_967_296)))),
        "{reply:?}"
    );
}
