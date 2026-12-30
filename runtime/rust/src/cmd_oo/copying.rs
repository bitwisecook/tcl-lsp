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

//! `oo::copy` and the `<cloned>` built-in: cloning an object, its methods and its namespace.

use super::native_method_cache::MethodTable;
use super::{err, native_context, wrong_args, Class, Method, ObjectPublication};
use crate::frame::{Var, VarHome};
use crate::interp::{Code, Command, Interp};
use crate::namespace::NsId;
use crate::obj;
use crate::obj::TclObj;
use std::collections::BTreeSet;
use std::rc::Rc;
use tcl_core_types::OoId;
use tcl_native_model::native_tcloo_method_definition::{
    NativeTclooCoreMethod, NativeTclooMethodPayloadType,
};

/// `<cloned>` object built-in (C's `TclOO_Object_Cloned`): copy the procedures
/// and variables of the origin object's instance namespace into this object's.
/// Invoked by `oo::copy`; a user `<cloned>` runs first and reaches this via
/// `next`.
pub(super) fn oo_object_cloned(interp: &mut Interp, obj: OoId, args: &[*mut TclObj]) -> Code {
    native_context::with_original_arguments(interp, args, |interp, originals| {
        if args.len() != 1 {
            return wrong_args(interp, b"my <cloned> originObject");
        }
        let src = oo_original_object!(interp, originals, 0);
        let namespace_of = |object| {
            let state = interp.oo.borrow();
            state.objects.get(&object).map(|object| object.var_ns)
        };
        let Some(source) = namespace_of(src) else {
            let name = oo_original_bytes!(interp, originals, 0);
            return super::introspection::not_object(interp, &name);
        };
        if let Some(target) = namespace_of(obj).filter(|target| *target != source) {
            if let Err(code) = interp.oo_clone_namespace(source, target) {
                return code;
            }
        }
        interp.set_result_bytes(b"");
        Code::Ok
    })
}

/// `oo::copy srcObject ?targetObject?` — clone an object (its class + per-object
/// methods/mixins).
pub(super) fn oo_copy_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    native_context::with_original_arguments(interp, argv, |interp, originals| {
        if argv.len() < 2 || argv.len() > 4 {
            return wrong_args(
                interp,
                b"oo::copy sourceName ?targetName? ?targetNamespace?",
            );
        }
        // The source resolves like a command (current namespace then global), so a
        // copy from inside a namespace still finds a global object (oo-15.1).
        let src = oo_original_object!(interp, originals, 1);
        if !interp.oo.borrow().objects.contains_key(&src) {
            let name = oo_original_bytes!(interp, originals, 1);
            return super::introspection::not_object(interp, &name);
        }
        if Some(src) == interp.oo.borrow().class_root {
            return interp.error_with_code(
                b"may not clone the class of classes",
                b"TCL OO CLONING_CLASS",
            );
        }
        // An empty target name or namespace is chosen as for `new`. The slot is
        // selected before the namespace is read, but a namespace that exists is
        // the error reported first.
        let mut publication = None;
        if argv.len() > 2 {
            let name = oo_original_bytes!(interp, originals, 2);
            if !name.is_empty() {
                publication = Some(interp.oo_publication(&name));
            }
        }
        let mut namespace = None;
        if argv.len() > 3 {
            let name = oo_original_bytes!(interp, originals, 3);
            if !name.is_empty() {
                if oo_checked!(interp, interp.resolve_namespace_name(&name)).is_some() {
                    let mut m = name;
                    m.extend_from_slice(b" refers to an existing namespace");
                    return err(interp, &m);
                }
                namespace = Some(name);
            }
        }
        let publication = match publication.transpose() {
            Ok(publication) => publication,
            Err(code) => return code,
        };
        let namespace = oo_checked!(
            interp,
            namespace
                .map(|name| interp.ensure_namespace_address(&name))
                .transpose()
        );
        let dst_id = match copy_object(interp, src, publication, namespace) {
            Ok(copy) => copy,
            Err(code) => return code,
        };
        let dst = interp.oo_name(dst_id);
        // Run the `<cloned>` method (a user override first, then oo::object's native
        // implementation via `next`) to copy the instance namespace's procedures
        // and variables from the source (oo-15.6, oo-15.8).
        let src_obj = obj::new_string_bytes(&interp.oo_name(src));
        unsafe { obj::incr_ref_count(src_obj) };
        // A `wrong # args` from a user `<cloned>` names the new object (C reports the
        // copy as `<obj> <cloned> …`), not the internal `my` (oo-15.9). Prime the
        // usage prefix the method body's run_proc consumes.
        let mut usage = dst.clone();
        usage.extend_from_slice(b" <cloned>");
        interp.oo.borrow_mut().fwd_usage = Some(usage);
        let code = interp.oo_invoke(dst_id, b"<cloned>", &[src_obj], false, None);
        interp.oo.borrow_mut().fwd_usage = None;
        unsafe { obj::decr_ref_count(src_obj) };
        oo_original_check!(interp, originals);
        if code == Code::Error {
            interp.append_frame_noline(b"while performing post-copy callback");
            let saved = interp.error_snapshot();
            if interp.oo.borrow().objects.contains_key(&dst_id) {
                interp.oo_destroy_bg(dst_id);
            }
            if let Err(first) = interp.error_restore(saved) {
                return interp.refuse_native_execution(first);
            }
        }
        if code != Code::Ok {
            return code;
        }
        // A `<cloned>` method may destroy the copy it runs on.
        if interp.oo.borrow().objects.contains_key(&dst_id) {
            interp.set_result(interp.oo_original_name(dst_id));
        } else {
            interp.set_result_bytes(b"");
        }
        Code::Ok
    })
}

/// Copy the definition of `source`, and of its class if it is one, to a new
/// object. No constructor runs, and declared properties stay behind.
pub(super) fn copy_object(
    interp: &mut Interp,
    source: OoId,
    publication: Option<ObjectPublication>,
    namespace: Option<NsId>,
) -> Result<OoId, Code> {
    let (object, class) = {
        let state = interp.oo.borrow();
        let object = &state.objects[&source];
        let class = state.classes.get(&source);
        let variables = object.variables.iter().chain(&object.private_variables);
        let class_variables = class
            .into_iter()
            .flat_map(|class| class.variables.iter().chain(&class.private_variables));
        let checked = variables
            .chain(class_variables)
            .try_for_each(|variable| variable.check_originals());
        checked.map(|()| (object.clone(), class.cloned()))
    }
    .map_err(|error| interp.report_cmd_error(error.into()))?;
    let methods = copied_methods(interp, &object.methods)?;
    let mut class = match class {
        None => None,
        Some(class) => Some(Class {
            methods: copied_methods(interp, &class.methods)?,
            constructor: checked_copy(interp, class.constructor.duplicate_declaration())?,
            destructor: checked_copy(interp, class.destructor.duplicate_declaration())?,
            private: BTreeSet::new(),
            readable_properties: Vec::new(),
            writable_properties: Vec::new(),
            facet_birth: Rc::new(()),
            ..class
        }),
    };
    if Some(source) == interp.oo.borrow().object_root {
        // The one method of `oo::object` that dispatch answers itself and a
        // copy of the class lists as its own.
        if let Some(class) = &mut class {
            let destroy = Method::builtin(
                |interp, object, args| interp.oo_builtin_destroy(object, args, None),
                NativeTclooMethodPayloadType::Core(NativeTclooCoreMethod::Destroy),
            );
            drop(class.methods.insert_generated(b"destroy".to_vec(), destroy));
        }
    }
    let copy = interp.oo_allocate(object.class, publication, namespace)?;
    let is_class = class.is_some();
    {
        let mut state = interp.oo.borrow_mut();
        if let Some(record) = state.objects.get_mut(&copy) {
            record.methods = methods;
            record.mixins = object.mixins;
            record.unexported = object.unexported;
            record.exported = object.exported;
            record.filters = object.filters;
            record.variables = object.variables;
            record.private_variables = object.private_variables;
        }
        if let Some(class) = class {
            state.classes.insert(copy, class);
        }
        state.recompute_native_method_class_cache(copy);
    }
    interp
        .native_property_structure_changed(copy, is_class)
        .map_err(|error| interp.report_cmd_error(error))?;
    Ok(copy)
}

fn checked_copy<T>(
    interp: &mut Interp,
    copied: Result<T, tcl_syntax::value::ValueError>,
) -> Result<T, Code> {
    interp
        .check_entered_native_operation()
        .map_err(|first| interp.refuse_native_execution(first))?;
    copied.map_err(|error| interp.report_cmd_error(error.into()))
}

/// A copied true-private method keeps its body but is only unexported.
fn copied_methods(interp: &mut Interp, methods: &MethodTable) -> Result<MethodTable, Code> {
    let copied = checked_copy(interp, methods.duplicate_declarations())?;
    for method in copied.values() {
        method.set_private(false);
    }
    Ok(copied)
}

impl Interp {
    /// Copy the procedures and variables of namespace `src_ns` into `dst_ns`
    /// (C's `TclCopyNamespaceProcedures`/`Variables`, used by `<cloned>`).
    pub(super) fn oo_clone_namespace(&mut self, src_ns: NsId, dst_ns: NsId) -> Result<(), Code> {
        let scope = crate::interp::native_operation_currency::NativeOperationScope::enter(self)
            .map_err(|first| self.refuse_native_execution(first))?;
        let source_holder = self.native_namespace_token_at(src_ns).ok_or_else(|| {
            self.refuse_native_access(
                tcl_syntax::raw_string::NativeValueAccessRefusal::CommandProtocolUnavailable(
                    "original clone source namespace",
                ),
            )
        })?;
        let destination_holder = self.native_namespace_token_at(dst_ns).ok_or_else(|| {
            self.refuse_native_access(
                tcl_syntax::raw_string::NativeValueAccessRefusal::CommandProtocolUnavailable(
                    "original clone destination namespace",
                ),
            )
        })?;
        let source_lifecycle = source_holder.lifecycle();
        let destination_lifecycle = destination_holder.lifecycle();
        if !self.original_publication_namespace_is_current(src_ns, &source_holder, source_lifecycle)
            || !self.original_publication_namespace_is_current(
                dst_ns,
                &destination_holder,
                destination_lifecycle,
            )
        {
            return Err(Code::Error);
        }
        // Procedures (skip built-ins like the per-object `my`/`myclass`).
        let names: Vec<Vec<u8>> = self
            .namespaces()
            .command_names(src_ns)
            .iter()
            .map(|n| n.to_vec())
            .collect();
        // The destination namespace's FQN, for re-pointing copied procs.
        let dst_qual = self.namespaces().qualified_name(dst_ns);
        for n in &names {
            // Bind the resolved command before borrowing mutably (the `Ref` from
            // `namespaces()` must be dropped first).
            let cmd = self.namespaces().resolve(src_ns, n);
            if let Some(Command::Proc(def)) = cmd {
                // Re-point the copy to the destination namespace, so its body's
                // `variable`/unqualified names resolve there, not in the source.
                let fqn = tcl_syntax::naming::rooted_member_key_bytes(&dst_qual, n);
                let duplicate = def.duplicate(dst_ns, fqn);
                scope
                    .currency()
                    .ensure_current_or_refuse()
                    .map_err(|first| self.refuse_native_execution(first))?;
                if !self.original_publication_namespace_is_current(
                    src_ns,
                    &source_holder,
                    source_lifecycle,
                ) || !self.original_publication_namespace_is_current(
                    dst_ns,
                    &destination_holder,
                    destination_lifecycle,
                ) {
                    return Err(Code::Error);
                }
                let duplicate = duplicate.map_err(|error| self.report_cmd_error(error.into()))?;
                self.bind_command_replacement(dst_ns, n, Command::Proc(duplicate));
                scope
                    .currency()
                    .ensure_current_or_refuse()
                    .map_err(|first| self.refuse_native_execution(first))?;
                if !self.original_publication_namespace_is_current(
                    src_ns,
                    &source_holder,
                    source_lifecycle,
                ) || !self.original_publication_namespace_is_current(
                    dst_ns,
                    &destination_holder,
                    destination_lifecycle,
                ) {
                    return Err(Code::Error);
                }
            }
        }
        if !self.original_publication_namespace_is_current(src_ns, &source_holder, source_lifecycle)
            || !self.original_publication_namespace_is_current(
                dst_ns,
                &destination_holder,
                destination_lifecycle,
            )
        {
            return Err(Code::Error);
        }
        self.copy_namespace_variables(src_ns, dst_ns)?;
        scope
            .currency()
            .ensure_current_or_refuse()
            .map_err(|first| self.refuse_native_execution(first))
    }

    /// Give `target` the variables of `source` whose names it does not have:
    /// values are copied, links lead to the same variable, and constants stay
    /// constant. Read traces of the source run and can add more variables.
    fn copy_namespace_variables(&mut self, source: NsId, target: NsId) -> Result<(), Code> {
        let mut seen = BTreeSet::new();
        loop {
            let mut names = self.namespaces().var_table(source).namespace_cell_names();
            names.retain(|name| seen.insert(name.clone()));
            if names.is_empty() {
                return Ok(());
            }
            for name in names {
                let wanted = {
                    let namespaces = self.namespaces();
                    let has = |table| namespaces.var_table(table).has_native_namespace_cell(&name);
                    has(source) && !has(target)
                };
                if wanted {
                    self.copy_namespace_variable(source, target, &name)?;
                }
            }
        }
    }

    fn copy_namespace_variable(
        &mut self,
        source: NsId,
        target: NsId,
        name: &[u8],
    ) -> Result<(), Code> {
        enum Kind {
            Undefined,
            Scalar,
            Array(Vec<Vec<u8>>),
            Link(crate::frame::Link),
        }
        let own = VarHome::Namespace(source);
        let kind = {
            let namespaces = self.namespaces();
            let table = namespaces.var_table(source);
            let kind = match table.cell(name).as_deref() {
                Some(Var::Scalar(_)) => Kind::Scalar,
                Some(Var::Array(_)) => Kind::Array(
                    table
                        .capture_array_cell(name)
                        .and_then(|array| array.search_keys())
                        .unwrap_or_default(),
                ),
                Some(Var::Link(link)) if link.home != own || link.name != name => {
                    Kind::Link(link.clone())
                }
                _ => Kind::Undefined,
            };
            kind
        };
        match kind {
            Kind::Undefined => {
                crate::vars::declare_namespace_variable(&mut self.namespaces_mut(), target, name);
            }
            Kind::Scalar => {
                let failure = self.fire_namespace_read_trace(source, name, None)?;
                if let Some(reason) = failure {
                    return Err(self.var_trace_error(name, b"read", &reason));
                }
                let value = self
                    .namespaces()
                    .var_table(source)
                    .load_scalar(name)
                    .map(obj::NativeObjectLifetime::retain);
                // The read trace can also delete the namespace of the copy.
                let live = !self.namespaces().namespace_variables_are_deleted(target);
                let Some(value) = value.filter(|_| live) else {
                    return Err(self.removed_by_read_trace(name, None));
                };
                let mut namespaces = self.namespaces_mut();
                let constant = namespaces.var_table(source).is_constant(name);
                let table = namespaces.var_table_mut(target);
                let stored = table.store_scalar(name, value.as_ptr());
                if constant {
                    table.mark_constant(name);
                }
                drop(namespaces);
                stored.map_err(|error| crate::builtins::var_error(self, name, error))?;
            }
            Kind::Array(keys) => {
                let created = self
                    .namespaces_mut()
                    .var_table_mut(target)
                    .ensure_array(name);
                created.map_err(|error| crate::builtins::var_error(self, name, error))?;
                for key in keys {
                    self.copy_array_element(source, target, name, &key)?;
                }
            }
            Kind::Link(link) => {
                let link = link
                    .new_binding()
                    .map_err(|error| self.report_cmd_error(error.into()))?;
                self.namespaces_mut()
                    .var_table_mut(target)
                    .insert_link(name, link);
            }
        }
        self.namespaces_mut()
            .var_table_mut(target)
            .mark_namespace_declared(name);
        Ok(())
    }

    fn copy_array_element(
        &mut self,
        source: NsId,
        target: NsId,
        name: &[u8],
        key: &[u8],
    ) -> Result<(), Code> {
        let failure = self.fire_namespace_read_trace(source, name, Some(key))?;
        if let Some(reason) = failure {
            // An element whose read trace fails stays behind.
            if self.namespaces().var_table(source).is_array(name) {
                return Ok(());
            }
            let display = [name, b"(", key, b")"].concat();
            return Err(self.var_trace_error(&display, b"read", &reason));
        }
        let value = self
            .namespaces()
            .var_table(source)
            .load_elem(name, key)
            .map(obj::NativeObjectLifetime::retain);
        let Some(value) = value else {
            if self.namespaces().var_table(source).is_array(name) {
                return Ok(());
            }
            return Err(self.removed_by_read_trace(name, Some(key)));
        };
        let stored =
            self.namespaces_mut()
                .var_table_mut(target)
                .store_elem(name, key, value.as_ptr());
        stored.map_err(|error| crate::builtins::var_error(self, name, error))
    }
}
