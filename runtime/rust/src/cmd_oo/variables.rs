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

//! The variables of an object: the methods `variable` and `varname`, and the
//! private ones of TIP 500 (Tcl 9.0).

use tcl_core_types::OoId;

use super::{not_object, obj_bytes, wrong_call_args};
use crate::interp::{Code, Interp};
use crate::namespace::NsId;
use crate::obj::{self, TclObj};

/// The name in the namespace of `object` of its variable `name` as the calling
/// method sees it: `<creation id> : <name>` if the definition that has the
/// method declares it private, and `object` follows that definition.
fn storage_name(interp: &Interp, object: OoId, name: &[u8]) -> Vec<u8> {
    private_storage_name(interp, object, name).unwrap_or_else(|| name.to_vec())
}

fn private_storage_name(interp: &Interp, object: OoId, name: &[u8]) -> Option<Vec<u8>> {
    let (provider, is_object) = interp.calling_scope()?;
    let id = {
        let oo = interp.oo.borrow();
        let declared = if is_object {
            &oo.objects.get(&provider)?.private_variables
        } else {
            &oo.classes.get(&provider)?.private_variables
        };
        if !declared.iter().any(|declared| declared == name) {
            return None;
        }
        oo.objects.get(&provider)?.creation_id
    };
    let mut followed = interp.method_chain_faceted(object).into_iter();
    if !followed.any(|step| step == (provider, is_object)) {
        return None;
    }
    Some([format!("{id} : ").as_bytes(), name].concat())
}

/// `variable ?varName ...?`: link the variables of `object` into the calling
/// frame.
pub(super) fn link(interp: &mut Interp, object: OoId, args: &[*mut TclObj]) -> Code {
    let Some(namespace) = interp.oo.borrow().objects.get(&object).map(|o| o.var_ns) else {
        return not_object(interp, &interp.oo_name(object));
    };
    for &name in args {
        let name = obj_bytes(name);
        if name.windows(2).any(|pair| pair == b"::") {
            let message = [
                b"variable name \"",
                &name[..],
                b"\" illegal: must not contain namespace separator",
            ];
            return interp.error_with_code(&message.concat(), b"TCL UPVAR INVERTED");
        }
        if crate::frame::split_array_ref(&name).1.is_some() {
            let message = [
                b"can't define \"",
                &name[..],
                b"\": name refers to an element in an array",
            ];
            return interp.error_with_code(&message.concat(), b"TCL UPVAR LOCAL_ELEMENT");
        }
        let storage = storage_name(interp, object, &name);
        let code = link_one(interp, namespace, &name, &storage);
        if code != Code::Ok {
            return code;
        }
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

/// Link `local` in the running frame to `storage` in `namespace`.
pub(super) fn link_one(interp: &mut Interp, namespace: NsId, local: &[u8], storage: &[u8]) -> Code {
    match interp.object_variable_conflict(namespace, local, storage) {
        Some(crate::vars::LinkConflict::Itself) => crate::cmd_var::self_upvar_error(interp),
        Some(crate::vars::LinkConflict::Exists) => interp.error_with_code(
            &[b"variable \"", local, b"\" already exists"].concat(),
            b"TCL UPVAR EXISTS",
        ),
        None => {
            interp.make_variable_mapped(namespace, local, storage);
            Code::Ok
        }
    }
}

/// `varname varName`: the full name of a variable of `object`, which exists
/// from then on.
pub(super) fn full_name(interp: &mut Interp, object: OoId, args: &[*mut TclObj]) -> Code {
    let &[name] = args else {
        let (head, _) = interp.native_call();
        return wrong_call_args(interp, &head, b"varName");
    };
    let Some(namespace) = interp.oo.borrow().objects.get(&object).map(|o| o.var_ns) else {
        return not_object(interp, &interp.oo_name(object));
    };
    let name = obj_bytes(name);
    let written = if name.starts_with(b"::") {
        name.clone()
    } else {
        let storage = storage_name(interp, object, &name);
        [
            &interp.namespaces().qualified_name(namespace)[..],
            b"::",
            &storage,
        ]
        .concat()
    };
    match interp.object_variable_name(&written) {
        Ok(name) => {
            interp.set_result(obj::new_string_bytes(&name));
            Code::Ok
        }
        Err(reason) => {
            let message = [
                b"can't refer to \"",
                &written[..],
                b"\": ",
                reason.as_bytes(),
            ]
            .concat();
            let code = crate::interp::error_code_list(&[b"TCL", b"LOOKUP", b"VARIABLE", &name]);
            interp.error_with_code(&message, &code)
        }
    }
}
