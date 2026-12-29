//! `deletemethod` and `renamemethod` of `oo::define` and `oo::objdefine`.

use std::collections::{BTreeMap, BTreeSet};

use tcl_runtime_api::Completion;

use super::{DefTarget, Method, OoState, err_code};
use crate::interp::{Vm, ok};
use crate::value::Value;

/// What one class or object says of methods by name. A name has an entry, as
/// in C's method table, by a method or by an `export` or `unexport` alone.
struct MethodTable<'a> {
    methods: &'a mut BTreeMap<String, Method>,
    exported: &'a mut BTreeSet<String>,
    unexported: &'a mut BTreeSet<String>,
}

impl<'a> MethodTable<'a> {
    fn of(oo: &'a mut OoState, target: &DefTarget) -> Option<Self> {
        Some(match target {
            DefTarget::Class(class) => {
                let class = oo.classes.get_mut(class)?;
                Self {
                    methods: &mut class.methods,
                    exported: &mut class.exported,
                    unexported: &mut class.unexported,
                }
            }
            DefTarget::Object(object) => {
                let object = oo.objects.get_mut(object)?;
                Self {
                    methods: &mut object.methods,
                    exported: &mut object.exported,
                    unexported: &mut object.unexported,
                }
            }
        })
    }

    fn has(&self, name: &str) -> bool {
        self.methods.contains_key(name)
            || self.exported.contains(name)
            || self.unexported.contains(name)
    }

    fn remove(&mut self, name: &str) {
        self.methods.remove(name);
        self.exported.remove(name);
        self.unexported.remove(name);
    }

    fn rename(&mut self, from: &str, to: &str) {
        if let Some(method) = self.methods.remove(from) {
            self.methods.insert(to.to_owned(), method);
        }
        for names in [&mut *self.exported, &mut *self.unexported] {
            if names.remove(from) {
                names.insert(to.to_owned());
            }
        }
    }
}

fn no_such_method(name: &str) -> Completion<Value> {
    err_code(
        format!("method {name} does not exist"),
        &["TCL", "LOOKUP", "METHOD", name],
    )
}

/// `deletemethod name ?name ...?`: those ahead of an unknown name are gone.
pub(super) fn delete_methods(
    vm: &mut Vm,
    target: &DefTarget,
    names: &[Value],
) -> Completion<Value> {
    for name in names {
        let name = name.to_str();
        match MethodTable::of(&mut vm.oo, target) {
            Some(mut table) if table.has(&name) => table.remove(&name),
            _ => return no_such_method(&name),
        }
    }
    ok(Value::empty())
}

/// `renamemethod oldName newName`.
pub(super) fn rename_method(
    vm: &mut Vm,
    target: &DefTarget,
    from: &Value,
    to: &Value,
) -> Completion<Value> {
    let (from, to) = (from.to_str(), to.to_str());
    match MethodTable::of(&mut vm.oo, target) {
        Some(table) if table.has(&from) && from == to => err_code(
            "cannot rename method to itself",
            &["TCL", "OO", "RENAME_TO_SELF"],
        ),
        Some(table) if table.has(&from) && table.has(&to) => err_code(
            format!("method called {to} already exists"),
            &["TCL", "OO", "RENAME_OVER"],
        ),
        Some(mut table) if table.has(&from) => {
            table.rename(&from, &to);
            ok(Value::empty())
        }
        _ => no_such_method(&from),
    }
}
