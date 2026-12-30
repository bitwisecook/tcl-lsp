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

//! Creating classes and objects: the command publication, the `create`/`new`/`createWithNamespace` factory and the instance namespace.

use super::super::{
    method_invocation, native_context, native_method_cache, wrong_args, CallStep, Class,
    MethodInvocation, Object, ObjectPublication, OriginalObjectPublication,
};
use crate::interp::{Code, Command, Interp};
use crate::namespace::NsId;
use crate::obj::TclObj;
use tcl_core_types::OoId;
use tcl_native_model::native_tcloo_method_definition::{
    NativeTclooMethodPayloadType, NativeTclooMethodReportRole,
};

/// The namespace an object numbered `number` has unless a script names one.
fn object_namespace_name(number: u64) -> Vec<u8> {
    format!("::oo::Obj{number}").into_bytes()
}

fn empty_name(interp: &mut Interp, kind: &[u8]) -> Code {
    let message = [kind, b" name must not be empty"].concat();
    interp.error_with_code(&message, b"TCL OO EMPTY_NAME")
}

impl Interp {
    /// Select and validate one actual object-command publication before allocation.
    pub(in super::super) fn oo_publication(
        &mut self,
        original: &[u8],
    ) -> Result<ObjectPublication, Code> {
        let current = self.current_ns();
        let Some((namespace, simple)) = self
            .namespaces_mut()
            .oo_object_publication_at(current, original)
        else {
            return Err(self.report_cmd_error(
                tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                    "TclOO original object publication",
                )
                .into(),
            ));
        };
        self.retire_gate_hidden_object_in_slot(namespace, &simple);
        if self.has_visible_command_in_slot(namespace, &simple) {
            let Some(protocol) = self.name_policy_protocol() else {
                return Err(self.report_cmd_error(
                    tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                        "TclOO object collision naming issuer",
                    )
                    .into(),
                ));
            };
            let message = match protocol.recipe().oo_object_collision_message(original) {
                Ok(message) => message,
                Err(_) => {
                    return Err(self.report_cmd_error(
                        tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                            "TclOO object collision report",
                        )
                        .into(),
                    ));
                }
            };
            return Err(self.error_with_code(&message, b"TCL OO OVERWRITE_OBJECT"));
        }
        let report = self.namespaces().command_fqn_at(namespace, &simple);
        Ok(ObjectPublication {
            namespace,
            simple,
            report,
        })
    }

    /// Whether `method` is a factory built-in `class` answers. The metaclass
    /// `::oo::class` has no `new`; `block_unexported` applies the export state,
    /// under which `createWithNamespace` is hidden unless exported.
    pub(in super::super) fn class_factory_applies(
        &self,
        class: OoId,
        method: &[u8],
        block_unexported: bool,
    ) -> bool {
        if !self.oo.borrow().classes.contains_key(&class) {
            return false;
        }
        let record = || self.factory_export_record(class, method);
        match method {
            b"new" => {
                Some(class) != self.oo.borrow().class_root
                    && (!block_unexported || record() != Some(false))
            }
            b"create" => !block_unexported || record() != Some(false),
            b"createWithNamespace" => !block_unexported || record() == Some(true),
            _ => false,
        }
    }

    /// The class instantiation built-ins (`create`/`new`/`createWithNamespace`).
    /// Shared by external `$cls method …` dispatch and internal `my method …`
    /// dispatch, so a metaclass method can `my create …`. `args` are the
    /// arguments *after* the method name; `cmd` names the command for
    /// `wrong # args`. `block_unexported` honours an `unexport` of `create`/
    /// `new` (and the default-unexported `createWithNamespace`) for an external
    /// call; an internal call sees them all. Returns `None` when `method` is not
    /// an applicable built-in, so the caller falls through.
    pub(in super::super) fn oo_class_factory(
        &mut self,
        class: OoId,
        cmd: &[u8],
        method: &[u8],
        args: &[*mut TclObj],
        block_unexported: bool,
        original_argv: Option<&[*mut TclObj]>,
    ) -> Option<Code> {
        if !self.class_factory_applies(class, method, block_unexported) {
            return None;
        }
        // The words that reached the factory, as a usage message repeats them.
        let usage = |interp: &mut Interp, operands: &[u8]| match original_argv {
            Some(words) => interp.wrong_args_for_prefix(
                words,
                words.len().saturating_sub(args.len()),
                operands,
            ),
            None => wrong_args(interp, &[cmd, method, operands].join(&b' ')),
        };
        Some(native_context::with_original_arguments(
            self,
            args,
            |interp, originals| {
                let class_owner = oo_checked!(
                    interp,
                    native_context::OriginalOoTarget::capture(interp, class, true)
                );
                let invocation = |interp: &Interp| {
                    method_invocation(interp, class, Some(cmd), method, args, false, original_argv)
                };
                match method {
                    b"new" => {
                        let invocation = oo_checked!(interp, invocation(interp));
                        oo_checked!(interp, class_owner.check(interp));
                        interp.oo_new_ns(class, None, None, args, invocation)
                    }
                    b"createWithNamespace" => {
                        if args.len() < 2 {
                            return usage(interp, b"objectName namespaceName ?arg ...?");
                        }
                        let raw = oo_original_bytes!(interp, originals, 0);
                        oo_checked!(interp, class_owner.check(interp));
                        if raw.is_empty() {
                            return empty_name(interp, b"object");
                        }
                        let namespace = oo_original_bytes!(interp, originals, 1);
                        oo_checked!(interp, class_owner.check(interp));
                        if namespace.is_empty() {
                            return empty_name(interp, b"namespace");
                        }
                        let publication = match interp.oo_publication(&raw) {
                            Ok(publication) => publication,
                            Err(code) => return code,
                        };
                        if oo_checked!(interp, interp.resolve_namespace_name(&namespace)).is_some()
                        {
                            let error = oo_checked!(
                                interp,
                                interp.namespace_creation_conflict_error(&namespace)
                            );
                            return interp.report_cmd_error(error);
                        }
                        let invocation = oo_checked!(interp, invocation(interp));
                        oo_checked!(interp, class_owner.check(interp));
                        let namespace =
                            oo_checked!(interp, interp.ensure_namespace_address(&namespace));
                        oo_original_check!(interp, originals);
                        oo_checked!(interp, class_owner.check(interp));
                        interp.oo_new_ns(
                            class,
                            Some(publication),
                            Some(namespace),
                            &args[2..],
                            invocation,
                        )
                    }
                    b"create" => {
                        if args.is_empty() {
                            return usage(interp, b"objectName ?arg ...?");
                        }
                        let raw = oo_original_bytes!(interp, originals, 0);
                        oo_checked!(interp, class_owner.check(interp));
                        if raw.is_empty() {
                            return empty_name(interp, b"object");
                        }
                        let publication = match interp.oo_publication(&raw) {
                            Ok(publication) => publication,
                            Err(code) => return code,
                        };
                        let invocation = oo_checked!(interp, invocation(interp));
                        oo_checked!(interp, class_owner.check(interp));
                        interp.oo_new_ns(class, Some(publication), None, &args[1..], invocation)
                    }
                    _ => unreachable!("selected class factory"),
                }
            },
        ))
    }

    /// Number the next object, passing over numbers whose namespace a script
    /// has taken.
    pub(in super::super) fn next_oo_number(&mut self) -> Result<u64, tcl_cmd_core::CmdError> {
        loop {
            let number = {
                let mut oo = self.oo.borrow_mut();
                oo.counter += 1;
                oo.counter
            };
            let name = object_namespace_name(number);
            if self.resolve_namespace_name(&name)?.is_none() {
                return Ok(number);
            }
        }
    }

    /// The hidden namespace of the object numbered `number`.
    pub(in super::super) fn fresh_native_oo_namespace(&mut self, number: u64) -> NsId {
        self.ensure_command_owned_namespace(&object_namespace_name(number))
    }

    /// Publish an object of `class` without running a constructor. With no
    /// publication it is named after its namespace, and with no namespace it
    /// takes the next `::oo::ObjN`. An instance of a metaclass is a class.
    pub(in super::super) fn oo_allocate(
        &mut self,
        class: OoId,
        publication: Option<ObjectPublication>,
        namespace: Option<NsId>,
    ) -> Result<OoId, Code> {
        let scope = crate::interp::native_operation_currency::NativeOperationScope::enter(self)
            .map_err(|error| self.report_cmd_error(error.into()))?;
        let number = self
            .next_oo_number()
            .map_err(|error| self.report_cmd_error(error))?;
        let anonymous = publication.is_none();
        let publication = match publication {
            Some(publication) => publication,
            None => self.oo_publication(&object_namespace_name(number))?,
        };
        let var_ns = match namespace {
            Some(namespace) => namespace,
            None if anonymous => self
                .namespaces_mut()
                .ensure_command_owned_namespace_in_slot(publication.namespace, &publication.simple),
            None => self.fresh_native_oo_namespace(number),
        };
        native_context::install_object_helpers(self, var_ns);
        let object = self.oo.borrow_mut().allocate(publication.report.clone());
        self.oo
            .borrow_mut()
            .objects
            .insert(object, Object::new(class, var_ns, number));
        let mro = self.mro(class);
        let descends_from =
            |root: Option<OoId>| root.is_some() && mro.iter().any(|class| Some(*class) == root);
        let (object_root, class_root, configurable_root) = {
            let oo = self.oo.borrow();
            (oo.object_root, oo.class_root, oo.configurable_root)
        };
        if descends_from(class_root) {
            let mut facet = Class {
                supers: object_root.into_iter().collect(),
                ..Class::default()
            };
            // The instances of a configurable class (TIP 558) have `configure`,
            // and `property` works in their own definitions. Set before the
            // definition script runs, which resolves names where it was written.
            if descends_from(configurable_root) {
                let support = self
                    .oo_resolve_object_bytes(b"::oo::configuresupport::configurable")
                    .map_err(|error| self.report_cmd_error(error))?;
                facet.mixins = vec![support];
                facet.def_ns = Some(b"::oo::configuresupport::configurableobject".to_vec());
            }
            self.oo.borrow_mut().classes.insert(object, facet);
        }
        let original = OriginalObjectPublication::capture(self, object, scope.currency())
            .map_err(|error| self.oo_refused_publication(object, error))?;
        self.bind_command_replacement(
            publication.namespace,
            &publication.simple,
            Command::OoObject(object),
        );
        original
            .check(self, scope.currency())
            .and_then(|()| self.oo_register_my(object))
            .map_err(|error| self.oo_refused_publication(object, error))?;
        Ok(object)
    }

    /// Make an object of `class` and run its constructors on `args`.
    pub(in super::super) fn oo_new_ns(
        &mut self,
        class: OoId,
        publication: Option<ObjectPublication>,
        ns_override: Option<NsId>,
        args: &[*mut TclObj],
        invocation: MethodInvocation,
    ) -> Code {
        let _scope =
            match crate::interp::native_operation_currency::NativeOperationScope::enter(self) {
                Ok(scope) => scope,
                Err(error) => return self.report_cmd_error(error.into()),
            };
        let object = match self.oo_allocate(class, publication, ns_override) {
            Ok(object) => object,
            Err(code) => return code,
        };
        let mro = self.mro(class);
        let is_metaclass = self.oo.borrow().classes.contains_key(&object);

        // Constructor dispatch runs along the *class* MRO (objects can't define
        // constructors), with the object as `self`; the chain is the
        // constructor-providing classes in MRO order (so `next` chains). For a
        // metaclass instance, `::oo::class` contributes a synthetic constructor
        // that applies the (optional) definition-script argument.
        let chain: Vec<CallStep> = mro
            .iter()
            .filter(|c| {
                self.class_has_ctor(**c)
                    || (is_metaclass && Some(**c) == self.oo.borrow().class_root)
            })
            .map(|c| CallStep {
                method_owner: None,
                is_object: false,
                filter: None,
                synthetic_type: (Some(*c) == self.oo.borrow().class_root
                    && !self.class_has_ctor(*c))
                .then_some(NativeTclooMethodPayloadType::ClassConstructor),
                declaring_facet: None,
                provider: *c,
                method: Vec::new(),
            })
            .collect();
        if !chain.is_empty() {
            let chain =
                native_method_cache::ReachedMethodChain::from(native_method_cache::retain_owners(
                    &self.oo.borrow(),
                    chain,
                    NativeTclooMethodReportRole::Constructor,
                ))
                .with_report_role(NativeTclooMethodReportRole::Constructor);
            let run = crate::cmd_coro::until_terminated(|| {
                self.run_with_tailcalls(|interp| {
                    interp.oo_run(object, chain, 0, b"", args, invocation)
                })
            });
            let code = match run {
                Ok(code) => code,
                Err(terminated) => {
                    crate::cmd_coro::without_yield(|| self.discard_unconstructed(object));
                    terminated.resume()
                }
            };
            if code == Code::Error {
                // A failed constructor tears the partially-built object down,
                // running its destructor (C: the object is deleted, firing the
                // destructor chain), then re-raises the constructor's error.
                let snap = self.error_snapshot();
                self.discard_unconstructed(object);
                if let Err(first) = self.error_restore(snap) {
                    return self.refuse_native_execution(first);
                }
                let _ = self.check_entered_native_operation();
                return Code::Error;
            }
            // A constructor that destroys its own object (`[self] destroy`)
            // leaves nothing to return: `new`/`create` fails (oo-30.1/30.2,
            // Bug 2903011).
            if !self.oo.borrow().objects.contains_key(&object) {
                return self.error_with_code(b"object deleted in constructor", b"TCL OO STILLBORN");
            }
        }
        // With no constructor in the MRO, extra construction arguments are
        // silently ignored (matching tclsh9.0 — the default constructor is a
        // no-op that does not validate its argument count).
        self.set_result(self.oo_original_name(object));
        Code::Ok
    }

    /// Destroys an object whose constructor did not complete.
    fn discard_unconstructed(&mut self, object: OoId) {
        if self.oo.borrow().objects.contains_key(&object) {
            self.oo_destroy_bg(object);
        }
        // `oo_destroy_bg` removes the object; clean up the class facet
        // (a failed metaclass instantiation) and the command too.
        let _ = self.retire_native_properties(object);
        self.mark_original_oo_record_torn_down(object);
        self.retire_original_oo_object_record(object);
        self.retire_original_oo_class_record(object);
        self.retire_oo_command_identity(object);
        self.oo.borrow_mut().names.remove(&object);
    }
}
