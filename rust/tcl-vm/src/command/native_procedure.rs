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

//! Native declaration references are independent of Rust lifetime transports.

use super::{ProcDef, Value};
use std::cell::RefCell;
use std::ops::Deref;
use std::rc::Rc;
use tcl_runtime_api::native_procedure_roles::{
    NativeProcedureRoleLedger, NativeProcedureRoleOwner,
};

/// Resources held once by an actual native procedure declaration.
#[derive(Default)]
pub(crate) struct NativeProcedureResources {
    roles: NativeProcedureRoleLedger,
    original_jim_import: bool,
    objects: RefCell<Option<Vec<Value>>>,
    foreign_body: RefCell<Option<crate::compiled::CompiledUnit>>,
    statics: RefCell<Option<Rc<crate::vars::StaticVariables>>>,
    location: RefCell<Option<NativeProcedureLocation>>,
    jim_namespace: RefCell<Option<Value>>,
    compiled_names: RefCell<Option<Vec<Option<tcl_core_types::NameBytes>>>>,
}

struct NativeProcedureLocation {
    name: String,
    command_namespace: tcl_core_types::NsId,
    simple: tcl_core_types::NameBytes,
    body_namespace: crate::interp::ProcedureNamespace,
}

impl NativeProcedureResources {
    pub(crate) fn references(&self) -> usize {
        self.roles.references()
    }

    fn retire(&self) {
        let foreign_body = self.foreign_body.borrow_mut().take();
        let statics = self.statics.borrow_mut().take();
        let namespace = self.jim_namespace.borrow_mut().take();
        // Take the complete owner list before running primary free hooks:
        // a body literal may itself own a procedure reference.
        let objects = self.objects.borrow_mut().take();
        drop(self.compiled_names.borrow_mut().take());
        drop(foreign_body);
        drop(statics);
        drop(namespace);
        if let Some(objects) = objects {
            for original in objects {
                let lifetime = original.native_lifetime_lease();
                drop(original);
                lifetime.value().retire_unowned_native_header();
            }
        }
    }
}

impl NativeProcedureRoleOwner for ProcDef {
    fn native_procedure_role_ledger(&self) -> &NativeProcedureRoleLedger {
        &self.native_resources.roles
    }

    fn retire_native_procedure_resources(declaration: &Rc<Self>) {
        declaration
            .body_src
            .clear_native_procedure_bytecode_context(declaration);
        declaration.native_resources.retire();
    }
}

/// One actual Proc reference, acquired by an intrep or a running body.
/// Cloning this capsule models a native reference increment.
pub(crate) struct NativeProcedureReference {
    role: tcl_runtime_api::native_procedure_roles::NativeProcedureReference<ProcDef>,
}

impl NativeProcedureReference {
    pub(crate) fn acquire(declaration: &Rc<ProcDef>) -> Self {
        Self {
            role: tcl_runtime_api::native_procedure_roles::NativeProcedureReference::acquire(
                declaration,
            )
            .expect("live native procedure declaration"),
        }
    }

    pub(crate) fn declaration(&self) -> &Rc<ProcDef> {
        self.role.owner()
    }
}

impl Clone for NativeProcedureReference {
    fn clone(&self) -> Self {
        Self {
            role: self.role.clone(),
        }
    }
}

/// One command binding. Cloned command views share its single native role.
pub struct NativeProcedureCommand {
    declaration: Rc<ProcDef>,
    binding: tcl_runtime_api::native_procedure_roles::NativeProcedureBinding<ProcDef>,
}

impl Clone for NativeProcedureCommand {
    fn clone(&self) -> Self {
        Self {
            declaration: self.declaration(),
            binding: self.binding.clone(),
        }
    }
}

fn retain_procedure_original(original: &mut Value, objects: &mut Vec<Value>) {
    let lifetime = original.native_lifetime_lease().into_value();
    objects.push(std::mem::replace(original, lifetime).into_native_reference());
}

impl NativeProcedureCommand {
    pub(crate) fn new(declaration: ProcDef) -> Self {
        Self::new_with_namespace_helper(declaration, None)
    }

    pub(crate) fn new_with_namespace_helper(
        mut declaration: ProcDef,
        helper: Option<tcl_native_model::native_jim_lookup::NativeJimNamespaceHelper>,
    ) -> Self {
        declaration.native_resources = Rc::new(NativeProcedureResources {
            original_jim_import: helper.is_some_and(|helper| {
                helper.kind()
                    == tcl_native_model::native_jim_lookup::NativeJimNamespaceHelperKind::Import
            }),
            ..NativeProcedureResources::default()
        });
        *declaration.native_resources.foreign_body.borrow_mut() = declaration.body.take();
        *declaration.native_resources.statics.borrow_mut() = declaration.statics.take();
        *declaration.native_resources.location.borrow_mut() = Some(NativeProcedureLocation {
            name: declaration.name.clone(),
            command_namespace: declaration.command_ns_id,
            simple: declaration.simple_name.clone(),
            body_namespace: declaration.execution_namespace.clone(),
        });
        *declaration.native_resources.jim_namespace.borrow_mut() =
            declaration.native_jim_namespace.take();
        let mut objects = Vec::new();
        retain_procedure_original(&mut declaration.body_src, &mut objects);
        for parameter in &mut declaration.params {
            if let Some(default) = &mut parameter.default {
                retain_procedure_original(default, &mut objects);
            }
        }
        if let Some(parameters) = &mut declaration.native_parameters {
            retain_procedure_original(parameters, &mut objects);
        }
        for words in [&mut declaration.usage_name, &mut declaration.call_identity]
            .into_iter()
            .flatten()
        {
            for word in words {
                retain_procedure_original(word, &mut objects);
            }
        }
        *declaration.native_resources.objects.borrow_mut() = Some(objects);
        let declaration = Rc::new(declaration);
        let binding =
            tcl_runtime_api::native_procedure_roles::NativeProcedureBinding::new(&declaration)
                .expect("new native procedure declaration");
        Self {
            declaration,
            binding,
        }
    }

    pub(crate) fn declaration(&self) -> Rc<ProcDef> {
        self.binding
            .owner()
            .unwrap_or_else(|| Rc::clone(&self.declaration))
    }

    pub(crate) fn retire(&self) {
        self.binding.retire();
    }

    /// Transfer the new client data into the same actual command binding.
    /// All import/query transports see it through their shared binding.
    pub(crate) fn replace_declaration(&self, replacement: &Self) {
        self.binding
            .replace_from(&replacement.binding)
            .expect("new native procedure binding");
    }

    #[cfg(test)]
    pub(crate) fn relocate(
        &self,
        name: String,
        namespace: tcl_core_types::NsId,
        simple: tcl_core_types::NameBytes,
        body_namespace: tcl_core_types::ByteNamespacePath,
        jim_namespace: Option<Value>,
    ) {
        self.relocate_with_body_namespace(
            name,
            namespace,
            simple,
            crate::interp::ProcedureNamespace::Resolved {
                path: body_namespace,
                token: namespace,
            },
            jim_namespace,
        );
    }

    pub(crate) fn relocate_with_body_namespace(
        &self,
        name: String,
        namespace: tcl_core_types::NsId,
        simple: tcl_core_types::NameBytes,
        body_namespace: crate::interp::ProcedureNamespace,
        jim_namespace: Option<Value>,
    ) {
        let declaration = self.declaration();
        declaration
            .native_resources
            .roles
            .withdraw_compilation_custody();
        *declaration.native_resources.location.borrow_mut() = Some(NativeProcedureLocation {
            name,
            command_namespace: namespace,
            simple,
            body_namespace,
        });
        if declaration
            .native_resources
            .jim_namespace
            .borrow()
            .is_some()
        {
            *declaration.native_resources.jim_namespace.borrow_mut() = jim_namespace;
        }
    }
}

impl Deref for NativeProcedureCommand {
    type Target = Rc<ProcDef>;
    fn deref(&self) -> &Self::Target {
        &self.declaration
    }
}

impl ProcDef {
    pub(crate) fn original_compilation_request(
        &self,
        original: &tcl_runtime_api::SourceImage,
        namespace: &tcl_core_types::ByteNamespacePath,
        complete_prefix_len: usize,
        issuer: &tcl_runtime_api::native_compiler_pass::NativeCompilerPassOwner,
        interpreter: tcl_runtime_api::native_compilation::NativeInterpreterIdentity,
    ) -> Result<
        tcl_runtime_api::OriginalProcedureCompileRequest,
        tcl_runtime_api::native_procedure_compilation::OriginalProcedureCompileError,
    > {
        self.native_resources.roles.compilation_request(
            issuer,
            tcl_runtime_api::native_procedure_compilation::OriginalProcedureCompileInput {
                original: original.clone(),
                parameters: self
                    .params
                    .iter()
                    .map(|parameter| parameter.name.clone())
                    .collect(),
                binding_context:
                    tcl_runtime_api::native_procedure_compilation::OriginalProcedureBindingContext {
                        parameter_grammar: self.parameter_grammar,
                        has_static_bindings: self.native_resources.statics.borrow().is_some(),
                        has_adapter_bindings: self.call_identity.is_some()
                            || self.usage_name.is_some()
                            || self.lambda_term.is_some()
                            || self.native_resources.original_jim_import,
                    },
                namespace: tcl_runtime_api::native_compilation::NativeNamespaceContext {
                    path: namespace.clone(),
                    token: u64::from(self.actual_namespace_id().0),
                    interpreter,
                },
                complete_prefix_len,
                reported_name: self.actual_name(),
            },
        )
    }

    /// Only the actual selected-library publisher marks this declaration. Renames
    /// retain it; newly declared procedures cannot acquire it from source text.
    pub(crate) fn requires_original_jim_import_traversal(&self) -> bool {
        self.native_resources.original_jim_import
    }

    pub(crate) fn native_reference_count(&self) -> usize {
        self.native_resources.references()
    }

    pub(crate) fn retained_foreign_body(&self) -> Option<crate::compiled::CompiledUnit> {
        self.native_resources.foreign_body.borrow().clone()
    }

    pub(crate) fn retained_statics(&self) -> Option<Rc<crate::vars::StaticVariables>> {
        self.native_resources.statics.borrow().clone()
    }

    pub(crate) fn retained_jim_namespace(&self) -> Option<Value> {
        self.native_resources.jim_namespace.borrow().clone()
    }

    pub(crate) fn actual_name(&self) -> String {
        self.native_resources
            .location
            .borrow()
            .as_ref()
            .map_or_else(|| self.name.clone(), |location| location.name.clone())
    }

    pub(crate) fn actual_command_slot(
        &self,
    ) -> tcl_core_types::CommandSlot<tcl_core_types::NameBytes, tcl_core_types::NsId> {
        self.native_resources
            .location
            .borrow()
            .as_ref()
            .map_or_else(
                || tcl_core_types::CommandSlot {
                    namespace: self.command_ns_id,
                    simple: self.simple_name.clone(),
                },
                |location| tcl_core_types::CommandSlot {
                    namespace: location.command_namespace,
                    simple: location.simple.clone(),
                },
            )
    }

    pub(crate) fn actual_namespace_context(&self) -> crate::interp::ProcedureNamespace {
        self.native_resources
            .location
            .borrow()
            .as_ref()
            .map_or_else(
                || self.execution_namespace.clone(),
                |location| location.body_namespace.clone(),
            )
    }

    pub(crate) fn actual_namespace_id(&self) -> tcl_core_types::NsId {
        self.actual_namespace_context()
            .context()
            .resolved_token()
            .expect("operation requires a materialized procedure namespace")
    }

    /// Actual legacy recompile copies only formal records and their defaults.
    /// Native duplication of the source withdraws its Bytecode primary.
    pub(crate) fn duplicate_for_native_recompilation(
        &self,
        strings: tcl_syntax::native_string::NativeStringProtocol,
    ) -> NativeProcedureCommand {
        let mut duplicate = self.clone();
        duplicate.name = self.actual_name();
        let slot = self.actual_command_slot();
        duplicate.command_ns_id = slot.namespace;
        duplicate.simple_name = slot.simple;
        duplicate.execution_namespace = self.actual_namespace_context();
        duplicate.body_src = self.body_src.duplicate_native_object_in(strings);
        duplicate.body = None;
        NativeProcedureCommand::new(duplicate)
    }
}

impl ProcDef {
    pub(crate) fn retain_native_compiled_names(
        &self,
        names: Vec<Option<tcl_core_types::NameBytes>>,
    ) {
        *self.native_resources.compiled_names.borrow_mut() = Some(names);
    }

    pub(crate) fn native_compiled_name(
        &self,
        index: usize,
    ) -> Result<Vec<u8>, tcl_syntax::native_string::NativeStringUnavailable> {
        let unavailable = tcl_syntax::native_string::NativeStringUnavailable::StringUpdater;
        if self.native_resources.roles.is_retired() {
            return Err(unavailable);
        }
        let names = self.native_resources.compiled_names.borrow();
        let names = names.as_ref().ok_or(unavailable)?;
        Ok(names
            .get(index)
            .and_then(Option::as_ref)
            .map_or_else(Vec::new, |name| name.as_bytes().to_vec()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Param;
    use tcl_core_types::{ByteNamespacePath, ROOT_NS};
    use tcl_native_model::native_procedure::{
        NativeProcedureActivationProtocol, NativeProcedureCompilationPurpose,
        NativeProcedureRecompileAction,
    };

    fn declaration(body: Value, default: Value) -> NativeProcedureCommand {
        NativeProcedureCommand::new(ProcDef {
            formals: crate::command::FormalParameterCache::default(),
            native_resources: Rc::default(),
            name: "p".into(),
            command_ns_id: ROOT_NS,
            simple_name: "p".into(),
            execution_namespace: crate::interp::ProcedureNamespace::Resolved {
                path: ByteNamespacePath::root(),
                token: ROOT_NS,
            },
            params: vec![Param {
                name: "x".into(),
                default: Some(default),
            }],
            parameter_grammar: tcl_dialect::ParameterGrammar::Tcl,
            has_args: false,
            native_parameters: None,
            native_jim_namespace: None,
            native_header: tcl_dialect::NativeProcedureHeaderCompilation::Absent,

            statics: None,
            body: None,
            body_src: body,
            body_location: None,
            usage_name: None,
            call_identity: None,
            lambda_term: None,
        })
    }

    fn modified_declaration(change: impl FnOnce(&mut ProcDef)) -> NativeProcedureCommand {
        let seed = declaration(
            Value::new_native_string_bytes(b"return $x".as_slice()),
            Value::new_native_string_bytes(b"DEFAULT".as_slice()),
        );
        let mut original = seed.declaration().as_ref().clone();
        change(&mut original);
        NativeProcedureCommand::new(original)
    }

    fn request_for_declaration(
        command: &NativeProcedureCommand,
        issuer: &tcl_runtime_api::native_compiler_pass::NativeCompilerPassOwner,
    ) -> tcl_runtime_api::OriginalProcedureCompileRequest {
        let source = tcl_runtime_api::SourceImage::native(*b"return $x");
        command
            .declaration()
            .original_compilation_request(
                &source,
                &ByteNamespacePath::root(),
                source.len(),
                issuer,
                tcl_runtime_api::native_compilation::NativeInterpreterIdentity {
                    owner: 11,
                    interpreter: 2,
                },
            )
            .unwrap()
    }

    fn compilation_issuer() -> tcl_runtime_api::native_compiler_pass::NativeCompilerPassOwner {
        tcl_runtime_api::native_compiler_pass::NativeCompilerPassOwner::new(
            tcl_runtime_api::native_compilation::NativeInterpreterIdentity {
                owner: 11,
                interpreter: 2,
            },
        )
    }

    #[test]
    fn original_compilation_formals_use_the_captured_binding_grammar() {
        use tcl_dialect::ParameterGrammar::{Jim, Tcl};
        use tcl_syntax::formal_params::FormalByteArgumentBinding;
        let issuer = compilation_issuer();
        for grammar in [Tcl, Jim] {
            let command = modified_declaration(|procedure| {
                procedure.parameter_grammar = grammar;
                procedure.params[0].name = "&x".into();
                procedure.params[0].default = None;
            });
            let original = command.declaration();
            let plan = tcl_syntax::formal_params::bind_formal_argument_bytes(
                &original.formal_parameters(),
                1,
                original.parameter_grammar,
            )
            .unwrap();
            let request = request_for_declaration(&command, &issuer);
            assert!(request.is_live());
            assert_eq!(request.binding_context().parameter_grammar, grammar);
            match grammar {
                Tcl => {
                    assert!(matches!(
                        plan.as_slice(),
                        [FormalByteArgumentBinding::Value { .. }]
                    ));
                    assert_eq!(
                        request.ordinary_formals().unwrap(),
                        request.target().parameters
                    );
                }
                Jim => {
                    assert!(matches!(
                        plan.as_slice(),
                        [FormalByteArgumentBinding::CallerLink { .. }]
                    ));
                    assert!(request.ordinary_formals().is_none());
                }
            }
            assert_eq!(original.native_reference_count(), 1);
        }
    }

    #[test]
    fn original_compilation_formals_decline_persistent_and_adapter_bindings() {
        let issuer = compilation_issuer();
        let changes: &[fn(&mut ProcDef)] = &[
            |procedure| {
                procedure.statics = Some(
                    crate::vars::VarArena::default().retain_statics(crate::vars::VarTable::new()),
                );
            },
            |procedure| procedure.call_identity = Some(vec![Value::string("method")]),
            |procedure| procedure.usage_name = Some(vec![Value::string("object method")]),
            |procedure| procedure.lambda_term = Some(Value::string("x {return $x}")),
        ];
        for change in changes {
            let command = modified_declaration(change);
            let request = request_for_declaration(&command, &issuer);
            assert!(request.is_live());
            assert_eq!(
                request.binding_context().parameter_grammar,
                tcl_dialect::ParameterGrammar::Tcl
            );
            assert!(
                request.binding_context().has_static_bindings
                    || request.binding_context().has_adapter_bindings
            );
            assert!(request.ordinary_formals().is_none());
        }
    }

    #[test]
    fn original_compilation_formals_retain_non_unicode_storage_keys() {
        let issuer = compilation_issuer();
        let command = modified_declaration(|procedure| {
            procedure.params[0].name = tcl_core_types::NameBytes::from(b"opaque\xff".as_slice());
        });
        let request = request_for_declaration(&command, &issuer);
        let parameters = request.ordinary_formals().unwrap();
        assert_eq!(parameters[0].as_bytes(), b"opaque\xff");
        assert!(std::str::from_utf8(parameters[0].as_bytes()).is_err());
        command.retire();
        assert!(request.ordinary_formals().is_none());
    }

    #[test]
    fn command_views_do_not_acquire_native_declaration_or_member_references() {
        let command = declaration(
            Value::new_native_string_bytes(b"return $x".as_slice()),
            Value::new_native_string_bytes(b"DEFAULT".as_slice()),
        );
        let proc = command.declaration();
        assert_eq!(proc.native_reference_count(), 1);
        assert_eq!(proc.body_src.native_object_reference_count(), 1);
        assert_eq!(
            proc.params[0]
                .default
                .as_ref()
                .unwrap()
                .native_object_reference_count(),
            1
        );
        let queries: Vec<_> = (0..20).map(|_| command.clone()).collect();
        let declarations: Vec<_> = queries
            .iter()
            .map(NativeProcedureCommand::declaration)
            .collect();
        assert_eq!(proc.native_reference_count(), 1);
        assert_eq!(proc.body_src.native_object_reference_count(), 1);
        assert_eq!(
            proc.params[0]
                .default
                .as_ref()
                .unwrap()
                .native_object_reference_count(),
            1
        );
        let local = NativeProcedureReference::acquire(&proc);
        let duplicate = local.clone();
        assert_eq!(proc.native_reference_count(), 3);
        drop(duplicate);
        drop(local);
        assert_eq!(proc.native_reference_count(), 1);
        drop(declarations);
        drop(queries);
        assert_eq!(proc.native_reference_count(), 1);
    }

    #[test]
    fn real_binding_retirement_releases_storage_despite_surviving_transports() {
        let member = Value::new_native_string_bytes(b"MEMBER".as_slice());
        let command = declaration(
            Value::list(vec![member.clone()]),
            Value::new_native_string_bytes(b"DEFAULT".as_slice()),
        );
        let query = command.clone();
        let proc = query.declaration();
        assert_eq!(member.native_object_reference_count(), 2);
        command.retire();
        assert_eq!(proc.native_reference_count(), 0);
        assert_eq!(proc.body_src.native_object_reference_count(), 0);
        assert!(proc.body_src.resident_string_bytes().is_none());
        assert_eq!(member.native_object_reference_count(), 1);
        // Explicit retirement is idempotent; query drops are memory-only.
        query.retire();
        drop(query);
        drop(command);
        assert_eq!(member.native_object_reference_count(), 1);
    }

    #[test]
    fn selected_legacy_replacement_updates_the_same_binding_and_retires_old_roles() {
        use tcl_dialect::TclVersion;
        use tcl_syntax::native_string::NativeStringProtocol;
        let command = declaration(
            Value::new_native_string_bytes(b"return $x".as_slice()),
            Value::new_native_string_bytes(b"DEFAULT".as_slice()),
        );
        let import = command.clone();
        let old = command.declaration();
        let native_local = NativeProcedureReference::acquire(&old);
        assert_eq!(old.native_reference_count(), 2);
        for version in [
            TclVersion::V8_4,
            TclVersion::V8_5,
            TclVersion::V8_6,
            TclVersion::V9_0,
            TclVersion::V9_1,
        ] {
            let protocol = NativeProcedureActivationProtocol::C(version);
            assert_eq!(
                protocol.recompilation_action(
                    NativeProcedureCompilationPurpose::CommandBody,
                    old.native_reference_count()
                ),
                Some(if matches!(version, TclVersion::V8_4 | TclVersion::V8_5) {
                    NativeProcedureRecompileAction::ReplaceSharedDeclaration
                } else {
                    NativeProcedureRecompileAction::RetainDeclaration
                })
            );
        }
        let replacement =
            old.duplicate_for_native_recompilation(NativeStringProtocol::C(TclVersion::V8_5));
        let fresh = replacement.declaration();
        command.replace_declaration(&replacement);
        assert!(Rc::ptr_eq(&import.declaration(), &fresh));
        assert_eq!(old.native_reference_count(), 1);
        assert_eq!(fresh.native_reference_count(), 1);
        assert!(!old.body_src.is_same_object(&fresh.body_src));
        let old_default = old.params[0].default.as_ref().unwrap();
        let new_default = fresh.params[0].default.as_ref().unwrap();
        assert!(old_default.is_same_object(new_default));
        assert_eq!(new_default.native_object_reference_count(), 2);
        drop(native_local);
        assert_eq!(old.native_reference_count(), 0);
        assert_eq!(new_default.native_object_reference_count(), 1);
    }

    #[test]
    fn relocation_withdraws_compilation_custody_before_the_next_compile() {
        use tcl_runtime_api::native_procedure_compilation::OriginalProcedureCompileError;
        let command = declaration(
            Value::new_native_string_bytes(b"return $x".as_slice()),
            Value::new_native_string_bytes(b"DEFAULT".as_slice()),
        );
        let original = command.declaration();
        let interpreter = tcl_runtime_api::native_compilation::NativeInterpreterIdentity {
            owner: 11,
            interpreter: 2,
        };
        let issuer =
            tcl_runtime_api::native_compiler_pass::NativeCompilerPassOwner::new(interpreter);
        let image = tcl_runtime_api::SourceImage::native(*b"return $x");
        let request = original
            .original_compilation_request(
                &image,
                &ByteNamespacePath::root(),
                image.len(),
                &issuer,
                interpreter,
            )
            .unwrap();
        assert!(request.is_live());
        command.relocate(
            "::N::q".into(),
            tcl_core_types::NsId(7),
            "q".into(),
            ByteNamespacePath::from_segments(["N"]),
            None,
        );
        assert!(Rc::ptr_eq(&original, &command.declaration()));
        assert_eq!(original.native_reference_count(), 1);
        assert!(
            !request.is_live(),
            "relocation itself withdraws the old context"
        );
        command.relocate(
            "p".into(),
            ROOT_NS,
            "p".into(),
            ByteNamespacePath::root(),
            None,
        );
        assert!(
            !request.is_live(),
            "returning to the original namespace cannot revive custody"
        );
        assert_eq!(
            original
                .original_compilation_request(
                    &image,
                    &ByteNamespacePath::root(),
                    image.len(),
                    &issuer,
                    interpreter,
                )
                .unwrap_err(),
            OriginalProcedureCompileError::ChangedOriginal
        );
        assert!(!request.is_live());
    }

    #[test]
    fn relocation_preserves_declaration_and_object_roles() {
        let command = declaration(
            Value::new_native_string_bytes(b"return $x".as_slice()),
            Value::new_native_string_bytes(b"DEFAULT".as_slice()),
        );
        let old = command.declaration();
        command.relocate(
            "q".into(),
            ROOT_NS,
            "q".into(),
            ByteNamespacePath::root(),
            None,
        );
        assert!(Rc::ptr_eq(&command.declaration(), &old));
        assert_eq!(old.actual_name(), "q");
        assert_eq!(old.actual_command_slot().simple.as_bytes(), b"q");
        assert_eq!(old.native_reference_count(), 1);
        assert_eq!(old.body_src.native_object_reference_count(), 1);
        assert_eq!(
            old.params[0]
                .default
                .as_ref()
                .unwrap()
                .native_object_reference_count(),
            1
        );
    }
}
