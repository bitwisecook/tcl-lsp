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

//! `deletemethod` and `renamemethod` of `oo::define` and `oo::objdefine`.

use std::collections::{BTreeMap, BTreeSet};

use super::{def_target, wrong_args, DefTarget, Method, OoState};
use crate::interp::{error_code_list, obj_bytes, Code, Interp};
use crate::obj::TclObj;

/// What one class or object says of methods by name. A name has an entry, as
/// in C's method table, by a method or by an `export` or `unexport` alone.
struct MethodTable<'a> {
    methods: &'a mut BTreeMap<Vec<u8>, Method>,
    visibility: [&'a mut BTreeSet<Vec<u8>>; 3],
}

impl<'a> MethodTable<'a> {
    fn of(oo: &'a mut OoState, target: &DefTarget) -> Option<Self> {
        Some(match target {
            DefTarget::Class(class) => {
                let class = oo.classes.get_mut(class)?;
                Self {
                    methods: &mut class.methods,
                    visibility: [
                        &mut class.exported,
                        &mut class.unexported,
                        &mut class.private,
                    ],
                }
            }
            DefTarget::Object(object) => {
                let object = oo.objects.get_mut(object)?;
                Self {
                    methods: &mut object.methods,
                    visibility: [
                        &mut object.exported,
                        &mut object.unexported,
                        &mut object.private,
                    ],
                }
            }
        })
    }

    fn has(&self, name: &[u8]) -> bool {
        self.methods.contains_key(name) || self.visibility.iter().any(|names| names.contains(name))
    }

    fn remove(&mut self, name: &[u8]) {
        self.methods.remove(name);
        for names in &mut self.visibility {
            names.remove(name);
        }
    }

    fn rename(&mut self, from: &[u8], to: &[u8]) {
        if let Some(method) = self.methods.remove(from) {
            self.methods.insert(to.to_vec(), method);
        }
        for names in &mut self.visibility {
            if names.remove(from) {
                names.insert(to.to_vec());
            }
        }
    }
}

/// Edit the target's table, which has an entry for `name` or raises C's error.
fn edit<T>(
    interp: &mut Interp,
    target: &DefTarget,
    name: &[u8],
    change: impl FnOnce(&mut MethodTable<'_>) -> T,
) -> Result<T, Code> {
    let changed = MethodTable::of(&mut interp.oo.borrow_mut(), target)
        .filter(|table| table.has(name))
        .map(|mut table| change(&mut table));
    changed.ok_or_else(|| {
        let message = [b"method ", name, b" does not exist"].concat();
        interp.error_with_code(
            &message,
            &error_code_list(&[b"TCL", b"LOOKUP", b"METHOD", name]),
        )
    })
}

/// `deletemethod name ?name ...?`: those ahead of an unknown name are gone.
pub(super) fn delete_methods(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 {
        return wrong_args(interp, b"deletemethod name ?name ...?");
    }
    let target = match def_target(interp) {
        Ok(target) => target,
        Err(code) => return code,
    };
    for &name in &argv[1..] {
        let name = obj_bytes(name);
        if let Err(code) = edit(interp, &target, &name, |table| table.remove(&name)) {
            return code;
        }
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

/// `renamemethod oldName newName`.
pub(super) fn rename_method(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let &[_, from, to] = argv else {
        return wrong_args(interp, b"renamemethod oldName newName");
    };
    let target = match def_target(interp) {
        Ok(target) => target,
        Err(code) => return code,
    };
    let (from, to) = (obj_bytes(from), obj_bytes(to));
    let taken = edit(interp, &target, &from, |table| {
        let taken = table.has(&to);
        if !taken {
            table.rename(&from, &to);
        }
        taken
    });
    match taken {
        Err(code) => code,
        Ok(true) if from == to => {
            interp.error_with_code(b"cannot rename method to itself", b"TCL OO RENAME_TO_SELF")
        }
        Ok(true) => {
            let message = [b"method called ", to.as_slice(), b" already exists"].concat();
            interp.error_with_code(&message, b"TCL OO RENAME_OVER")
        }
        Ok(false) => {
            interp.set_result_bytes(b"");
            Code::Ok
        }
    }
}
