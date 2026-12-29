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

use std::collections::BTreeSet;

use crate::interp::{Vm, ok};
use crate::value::Value;
use tcl_runtime_api::Completion;

use super::{OoId, OoState, Step, display, err_code, method_frame};

/// The storage name a TIP 500 private variable occupies in the object's
/// namespace: C's `PRIVATE_VARIABLE_PATTERN`, `"<creation id> : <name>"`,
/// where the id is the *declaring provider's*.
///
/// That is what keeps a `Base` and a `Derived` each declaring `X` from sharing
/// one slot — measured on tclsh 9.0.4 and 9.1b0, an object of such a `Derived`
/// holds both `20 : X` and `22 : X`.
pub(super) fn private_storage_name(creation_id: u64, name: &str) -> String {
    format!("{creation_id} : {name}")
}

/// The variables that the definitions of `provider` declare, and the private
/// ones among them.
fn declarations<'a>(oo: &'a OoState, provider: &Step) -> Option<(&'a [String], &'a [String])> {
    if provider.is_object {
        let object = oo.objects.get(&provider.provider)?;
        Some((&object.variables, &object.private_variables))
    } else {
        let class = oo.classes.get(&provider.provider)?;
        Some((&class.variables, &class.private_variables))
    }
}

/// The names in the namespace of `object` of all variables that a definition it
/// follows declares.
pub(super) fn declared_storage(oo: &OoState, object: OoId) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for step in oo.object_precedence(object) {
        let Some((public, private)) = declarations(oo, &step) else {
            continue;
        };
        names.extend(public.iter().cloned());
        let id = oo.objects.get(&step.provider).map_or(0, |o| o.creation_id);
        names.extend(private.iter().map(|name| private_storage_name(id, name)));
    }
    names
}

/// The full name of `name` in `object` as the running method sees it: private
/// if the definition that has the method declares it so, and `object` follows
/// that definition.
fn storage_name(vm: &Vm, object: OoId, name: &str) -> String {
    let private = method_frame(vm, vm.current_frame_id())
        .and_then(|frame| frame.chain.get(frame.index))
        .filter(|step| {
            let declared = declarations(&vm.oo, step);
            declared.is_some_and(|(_, private)| private.iter().any(|declared| declared == name))
                && if step.is_object {
                    step.provider == object
                } else {
                    let mut followed = vm.oo.object_precedence(object).into_iter();
                    followed
                        .any(|followed| !followed.is_object && followed.provider == step.provider)
                }
        })
        .and_then(|step| vm.oo.objects.get(&step.provider))
        .map(|provider| private_storage_name(provider.creation_id, name));
    let namespace = vm.oo.objects.get(&object).map_or("", |object| &object.ns);
    let name = private.as_deref().unwrap_or(name);
    format!("{}::{name}", display(namespace))
}

/// `variable ?varName ...?`: link the variables of `object` into the calling
/// frame.
pub(super) fn link(vm: &mut Vm, object: OoId, names: &[Value]) -> Completion<Value> {
    for name in names {
        let name = name.to_str();
        if name.contains("::") {
            return err_code(
                format!("variable name \"{name}\" illegal: must not contain namespace separator"),
                &["TCL", "UPVAR", "INVERTED"],
            );
        }
        if tcl_syntax::naming::split_element_ref(&name).is_some() {
            return err_code(
                format!("can't define \"{name}\": name refers to an element in an array"),
                &["TCL", "UPVAR", "LOCAL_ELEMENT"],
            );
        }
        let storage = storage_name(vm, object, &name);
        if let Err(error) = vm.link_object_variable(&name, &storage) {
            return crate::command::upvar_link_error(error, &storage, &name);
        }
    }
    ok(Value::empty())
}

/// `varname varName`: the full name of a variable of `object`, which exists
/// from then on.
pub(super) fn full_name(vm: &mut Vm, object: OoId, name: &Value) -> Completion<Value> {
    let name = name.to_str();
    let written = if name.starts_with("::") {
        name.to_string()
    } else {
        storage_name(vm, object, &name)
    };
    match vm.object_variable_name(&written) {
        Ok(name) => ok(Value::string(name)),
        Err(reason) => err_code(
            format!("can't refer to \"{written}\": {reason}"),
            &["TCL", "LOOKUP", "VARIABLE", &*name],
        ),
    }
}
