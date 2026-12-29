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

//! The helpers of method bodies: `callback`, `mymethod` and `link`, and
//! `initialise`, which runs a script in a class's own namespace.

use super::definition::def_target;
use super::{native_context, wrong_args, DefTarget};
use crate::interp::{Code, Interp, NativeAliasHeader};
use crate::obj;
use crate::obj::TclObj;
use std::rc::Rc;
use tcl_core_types::OoId;
use tcl_syntax::value::ValueOps;

/// The object whose method is running, or the error of a helper called outside
/// one.
fn method_object(interp: &mut Interp, argv: &[*mut TclObj]) -> Result<OoId, Code> {
    let activation = Some(interp.frames.borrow().current_activation());
    let object = interp
        .oo
        .borrow()
        .call_stack
        .iter()
        .rev()
        .find(|frame| frame.activation == activation)
        .map(|frame| frame.object);
    if let Some(object) = object {
        return Ok(object);
    }
    let head = interp
        .native_string_bytes(&argv[0])
        .map_err(|error| interp.report_cmd_error(error.into()))?
        .to_vec();
    Err(interp.native_oo_context_required(&head))
}

/// `callback method …` and `mymethod method …`: the words that call the method
/// on this object from anywhere.
pub(super) fn callback_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let object = match method_object(interp, argv) {
        Ok(object) => object,
        Err(code) => return code,
    };
    if argv.len() < 2 {
        return wrong_args(interp, b"callback method ...");
    }
    let Some(my) = interp.oo_my_command_name(object) else {
        return interp.error_with_code(b"no possible safe callback without my", b"TCL OO NO_MY");
    };
    let mut words = vec![obj::new_string_bytes(&my)];
    words.extend_from_slice(&argv[1..]);
    interp.set_result(interp.new_list_object(&words));
    Code::Ok
}

/// `link method …`, each a method or a `{command method}` pair: make commands
/// that call this object's methods, deleted along with it.
pub(super) fn link_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let object = match method_object(interp, argv) {
        Ok(object) => object,
        Err(code) => return code,
    };
    let Some(my) = interp.oo_my_command_name(object) else {
        return interp.error_with_code(
            b"cannot link to non-existent callback handle",
            b"TCL OO MY_GONE",
        );
    };
    native_context::with_original_arguments(interp, argv, |interp, originals| {
        interp.set_result_bytes(b"");
        for &item in &argv[1..] {
            let words = native_context::original_list_members(interp, item, originals);
            oo_original_check!(interp, originals);
            let words = oo_checked!(interp, words);
            let (command, method) = match words.as_slice() {
                [method] => (*method, *method),
                [command, method] => (*command, *method),
                _ => {
                    return interp.error_with_code(
                        b"bad link description; must only have one or two elements",
                        b"TCL OO CMDLINK_FORMAT",
                    )
                }
            };
            let written = oo_checked!(interp, interp.native_string_bytes(&command)).to_vec();
            let code = link(interp, object, &my, &written, method);
            oo_original_check!(interp, originals);
            if code != Code::Ok {
                return code;
            }
        }
        Code::Ok
    })
}

fn link(interp: &mut Interp, object: OoId, my: &[u8], written: &[u8], method: *mut TclObj) -> Code {
    let namespace = interp.oo.borrow().objects.get(&object).map(|o| o.var_ns);
    let name = match namespace {
        Some(namespace) if !tcl_syntax::naming::is_absolute_bytes(written) => {
            let holder = interp.namespaces().qualified_name(namespace).to_vec();
            tcl_syntax::naming::rooted_member_key_bytes(&holder, written)
        }
        _ => written.to_vec(),
    };
    let prefix = interp.new_list_object(&[obj::new_string_bytes(my), method]);
    let header = |object| Rc::new(NativeAliasHeader::new(obj::Owned::fresh(object)));
    let installed =
        interp.install_alias_objects(&name, header(obj::new_string_bytes(&name)), header(prefix));
    match installed {
        Ok(None) => {}
        Ok(Some(simple)) => return crate::cmd_alias::alias_loop_error(interp, &simple),
        Err(error) => return interp.report_cmd_error(error),
    }
    let (_, generation) = interp
        .resolve_dispatchable_with_generation(crate::namespace::GLOBAL, &name)
        .unzip();
    if let Some(generation) = generation.flatten() {
        let mut oo = interp.oo.borrow_mut();
        oo.links.entry(object).or_default().push(generation);
    }
    interp.set_result(obj::new_string_bytes(&name));
    Code::Ok
}

/// `initialise body`: run the script in the class's own namespace, in a frame
/// of its own.
pub(super) fn def_initialise(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 2 {
        let verb = oo_checked!(interp, interp.native_string_bytes(&argv[0])).to_vec();
        let verb = verb.rsplit(|byte| *byte == b':').next().unwrap_or(&verb);
        return wrong_args(interp, &[verb, b" body"].concat());
    }
    let class = match def_target(interp) {
        Ok(DefTarget::Class(class) | DefTarget::Object(class)) => class,
        Err(code) => return code,
    };
    let namespace = interp.oo.borrow().objects[&class].var_ns;
    let namespace = interp.namespaces().qualified_name(namespace).to_vec();
    let lambda = obj::Owned::fresh(interp.new_list_object(&[
        obj::new_string_bytes(b""),
        argv[1],
        obj::new_string_bytes(&namespace),
    ]));
    let head = obj::Owned::fresh(obj::new_string_bytes(b"::apply"));
    crate::cmd_proc::apply_cmd(interp, &[head.as_ptr(), lambda.as_ptr()])
}

impl Interp {
    /// Delete the commands `link` made for `object`, wherever a script moved
    /// them.
    pub(super) fn retire_linked_commands(&mut self, object: OoId) {
        let links = self.oo.borrow_mut().links.remove(&object);
        for generation in links.unwrap_or_default() {
            self.delete_command_generation(generation);
        }
    }
}
