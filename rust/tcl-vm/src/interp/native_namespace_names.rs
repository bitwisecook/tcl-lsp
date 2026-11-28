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

//! Original namespace-name conversion through actual retained namespace tokens.

use super::{Vm, native_name_queries::QueryNamespace, native_original_lookup::OriginalLookup};
use crate::Value;
use tcl_cmd_core::CmdError;
use tcl_core_types::{NsId, ROOT_NS};
use tcl_runtime_api::native_namespace_name::{
    NativeNamespaceNameCache as Cache, NativeNamespaceNameToken as Token,
};
use tcl_runtime_api::{Namespaces, native_compilation::NativeInterpreterIdentity};
use tcl_syntax::{
    native_namespace_name::{
        NativeNamespaceCurrentPrimary as Primary, NativeNamespaceObjectProducer as Producer,
    },
    value::ValueError,
};

mod jim_parent;

/// A reached C8.5 standalone ensemble namespace string-result stage.
/// Only this owner can issue it for the actual selected interpreter result.
pub(crate) struct OriginalEnsembleNamespaceResult<'a> {
    scope: &'a super::native_name_consumers::OriginalNameConsumerScope,
    result: &'a Value,
    namespace: Token,
    selected: NsId,
    lifecycle: tcl_syntax::native_namespace_name::NativeNamespaceLifecycle,
}

impl OriginalEnsembleNamespaceResult<'_> {
    fn check(&self, vm: &mut Vm) -> Result<(), CmdError> {
        self.scope.check(vm)?;
        let selected = vm.native_namespace_name_token(self.selected)?;
        let current = self.namespace.same_token(&selected)
            && self.namespace.lifecycle() == self.lifecycle
            && vm.with_native_interp_result(|actual| actual.is_same_object(self.result))?
            && !self.result.native_object_is_shared()
            && self.result.native_object_reference_count() == 1;
        self.scope
            .require(vm, current, "original ensemble namespace result owner")
    }

    pub(crate) fn bytes_for(&self, result: &Value) -> Result<&[u8], ValueError> {
        result.check_native_header()?;
        if !result.is_same_object(self.result)
            || result.native_object_is_shared()
            || result.native_object_reference_count() != 1
        {
            return Err(ValueError::CommandProtocolUnavailable(
                "original ensemble namespace result header",
            ));
        }
        Ok(self.namespace.full_name().as_bytes())
    }
}

impl Vm {
    /// Install explicit storage geometry for fixed tests; this supplies no native
    /// operand spelling, lookup receipt, or production visibility extension.
    #[cfg(test)]
    pub(crate) fn install_constructed_namespace_test_fixture(
        &mut self,
        path: tcl_core_types::ByteNamespacePath,
    ) -> NsId {
        self.declare_namespace_path_with_origin(path.clone(), true);
        let selected = self.definition_namespace_token_at_path(&path, true);
        drop(path);
        selected
    }

    /// Snapshot the selected physical namespace reporting owner without parsing
    /// display bytes back into a namespace or granting a callable identity.
    pub(crate) fn original_namespace_report_parts(
        &mut self,
        namespace: NsId,
    ) -> Result<tcl_runtime_api::NativeNamespaceReportParts, CmdError> {
        use super::native_name_consumers::OriginalNameConsumerScope;
        use tcl_runtime_api::NativeNamespaceReportParts;

        let scope = OriginalNameConsumerScope::enter_for_namespace(self, Some(namespace))?;
        let reached = (|| {
            let policy =
                self.name_policy_protocol()
                    .ok_or(ValueError::CommandProtocolUnavailable(
                        "namespace report naming issuer",
                    ))?;
            if !policy.recipe().is_jim084() {
                let path = self
                    .name_world
                    .borrow()
                    .ns_arena
                    .get(namespace.0 as usize)
                    .cloned()
                    .ok_or(ValueError::CommandProtocolUnavailable(
                        "original constructed namespace report path",
                    ))?;
                scope.check(self)?;
                return Ok(NativeNamespaceReportParts::CConstructed(path));
            }
            let original =
                self.with_jim_namespace_at(namespace, |holder| Ok(holder.native_lifetime_lease()))?;
            let context = self.native_jim_object_context()?;
            let check = |vm: &mut Vm| -> Result<(), CmdError> {
                scope.current_for_value(vm, original.value())?;
                let current_context = vm.native_jim_object_context()?;
                scope.require(
                    vm,
                    std::rc::Rc::ptr_eq(&context, &current_context),
                    "original namespace report Jim context",
                )?;
                let same_holder = vm.with_jim_namespace_at(namespace, |holder| {
                    Ok(holder.is_same_object(original.value()))
                })?;
                scope.require(vm, same_holder, "original namespace report Jim holder")
            };
            check(self)?;
            // This existing getter owns allocator/context binding and String
            // callback stages; the report path has no private converter.
            let bytes = self.native_name_operand_bytes_checked_using(original.value(), &check);
            check(self)?;
            let bytes = bytes?;
            let bound_context = original.value().native_jim_context()?;
            scope.require(
                self,
                std::rc::Rc::ptr_eq(&context, &bound_context),
                "original namespace report object context",
            )?;
            Ok(NativeNamespaceReportParts::JimFlat(bytes))
        })();
        scope.finish(self)?;
        reached
    }

    pub(crate) fn original_jim_canonical_namespace_object(
        &mut self,
        namespace: &Value,
        original: &Value,
        check: &impl Fn(&mut Vm) -> Result<(), CmdError>,
    ) -> Result<Value, CmdError> {
        use tcl_syntax::naming::{NativeJimNamespaceConstruction, NativeNameContext};

        check(self)?;
        let namespace = namespace.native_lifetime_lease();
        let original = original.native_lifetime_lease();
        let scope = super::native_operation_currency::NativeOperationScope::enter(self)?;
        let current = |vm: &mut Vm| {
            check(vm)?;
            let operation =
                super::native_numeric_ops::OriginalNumericOps::in_original_scope(vm, &scope)?;
            operation.current_for_value(namespace.value())?;
            operation.current_for_value(original.value())
        };
        current(self)?;
        let dialect = self.actual_native_invocation_dialect();
        let protocol = dialect
            .native_name_protocol()
            .filter(|protocol| protocol.is_jim084())
            .ok_or(ValueError::CommandProtocolUnavailable(
                "Jim canonical namespace issuer",
            ))?;
        let bytes = self.native_name_operand_bytes_checked_using(original.value(), &current);
        current(self)?;
        let bytes = bytes?;
        if let Some(absolute) = protocol
            .jim_namespace_absolute_canonical_input(&bytes)
            .map_err(|_| {
                ValueError::CommandProtocolUnavailable("Jim absolute canonical namespace")
            })?
        {
            let value = Value::from_native_string_bytes(absolute.selected());
            value.bind_native_jim_context(&self.native_jim_object_context()?)?;
            current(self)?;
            return Ok(value);
        }

        let is_current = self
            .with_jim_current_namespace(|current| Ok(current.is_same_object(namespace.value())))?;
        current(self)?;
        if is_current
            && let super::NamespaceExecutionContext::OriginalJim(context) =
                self.current_namespace_execution_context()
        {
            let reached = context.materialize_using(self, &current);
            current(self)?;
            reached?;
        }
        let namespace_bytes =
            self.native_name_operand_bytes_checked_using(namespace.value(), &current);
        current(self)?;
        let namespace_bytes = namespace_bytes?;
        let path = tcl_core_types::ByteNamespacePath::root();
        let context = NativeNameContext::with_jim_namespace(&path, &namespace_bytes);
        let construction = protocol
            .jim_namespace_construction(context, &bytes)
            .map_err(|_| ValueError::CommandProtocolUnavailable("Jim canonical construction"))?;
        let value = match construction {
            NativeJimNamespaceConstruction::RetainOriginal => original.value().clone(),
            NativeJimNamespaceConstruction::FreshString => {
                let projection = protocol
                    .jim_namespace_canonical_input(context, &bytes)
                    .map_err(|_| {
                        ValueError::CommandProtocolUnavailable("Jim canonical namespace name")
                    })?;
                Value::from_native_string_bytes(projection.selected())
            }
            NativeJimNamespaceConstruction::DuplicateNamespaceAndAppend => {
                let duplicate = namespace.value().duplicate_native_object_in(
                    tcl_syntax::native_string::NativeStringProtocol::Jim084,
                );
                current(self)?;
                let append = dialect.native_object_append_protocol(None).ok_or(
                    ValueError::CommandProtocolUnavailable("Jim canonical append issuer"),
                )?;
                let separator = Value::from_native_string_bytes(b"::".as_slice());
                let mut prepared = tcl_cmd_core::native_append::append_object(
                    &crate::value::VmAppendObjects,
                    append.recipe(),
                    Some(&duplicate),
                    &separator,
                )?;
                current(self)?;
                tcl_cmd_core::native_append::append_continuation(
                    &crate::value::VmAppendObjects,
                    &mut prepared,
                    original.value(),
                )?;
                current(self)?;
                prepared.into_value()
            }
        };
        value.bind_native_jim_context(&self.native_jim_object_context()?)?;
        current(self)?;
        Ok(value)
    }

    pub(crate) fn original_ensemble_namespace_result(
        &mut self,
        namespace: NsId,
        stage: tcl_syntax::native_namespace_name::NativeEnsembleNamespaceResultStage,
    ) -> Result<Value, CmdError> {
        use super::native_name_consumers::OriginalNameConsumerScope;
        use tcl_syntax::native_namespace_name::NativeEnsembleNamespaceResult;

        let scope = OriginalNameConsumerScope::enter_for_namespace(self, Some(namespace))?;
        let reached = (|| {
            let protocol = self
                .actual_native_invocation_dialect()
                .native_namespace_name_protocol()
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "ensemble namespace result issuer",
                ))?;
            let production = protocol
                .recipe()
                .ensemble_configuration_result(stage)
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "ensemble namespace result stage",
                ))?;
            if production == NativeEnsembleNamespaceResult::FreshObject {
                return self
                    .native_namespace_result_object(namespace, Producer::EnsembleConfiguration)
                    .map_err(CmdError::from);
            }
            let selected = namespace;
            let namespace = self.native_namespace_name_token(selected)?;
            let lifecycle = namespace.lifecycle();
            scope.require(
                self,
                protocol
                    .recipe()
                    .result_primary(Producer::EnsembleConfiguration, lifecycle)
                    .is_some(),
                "original ensemble namespace result lifetime",
            )?;
            let reuse =
                self.with_native_interp_result(|result| !result.native_object_is_shared())?;
            let retired = if reuse {
                None
            } else {
                self.native_c_result
                    .replace(Some(Value::new_native_string_bytes(b"".as_slice())))
            };
            let result = self.with_native_interp_result(Value::native_lifetime_lease)?;
            let original = OriginalEnsembleNamespaceResult {
                scope: &scope,
                result: result.value(),
                namespace,
                selected,
                lifecycle,
            };
            drop(retired);
            original.check(self)?;
            result
                .value()
                .initialise_original_ensemble_namespace_result(&original, &mut || {
                    original.check(self)
                })?;
            original.check(self)?;
            drop(original);
            Ok(result.into_value())
        })();
        scope.finish(self)?;
        reached
    }

    pub(crate) fn native_namespace_result_object(
        &mut self,
        namespace: NsId,
        producer: Producer,
    ) -> Result<Value, ValueError> {
        let dialect = self.actual_native_invocation_dialect();
        let Some(protocol) = dialect.native_namespace_name_protocol() else {
            if let Some(provider) = self.name_policy_protocol()
                && dialect.authored_namespace_result_recipe(provider).is_some()
            {
                return Value::authored_namespace_result(
                    &Namespaces::name_bytes(self, namespace),
                    producer,
                    provider,
                    dialect,
                );
            }
            if dialect.native_string_protocol()
                == Some(tcl_syntax::native_string::NativeStringProtocol::Jim084)
                && matches!(producer, Producer::Current | Producer::CodeContext)
            {
                let recipe = dialect.native_jim_lookup_protocol().ok_or(
                    ValueError::CommandProtocolUnavailable("Jim original namespace result recipe"),
                )?;
                if namespace != self.current_ns_id() {
                    return Err(ValueError::CommandProtocolUnavailable(
                        "Jim original namespace result frame",
                    ));
                }
                let original = self.with_jim_current_namespace(|original| Ok(original.clone()))?;
                let bytes = tcl_syntax::value::ValueOps::native_string_bytes(self, &original)?;
                let name = recipe.namespace_current_result(&bytes);
                let value = Value::from_native_string_cache(
                    tcl_syntax::native_object::NativeObjectCacheSnapshot::JimString {
                        num_chars: None,
                    },
                    dialect,
                    Some((
                        name.into(),
                        tcl_syntax::native_string::NativeStringStorageIdentity::Allocated,
                    )),
                )?;
                value.bind_native_jim_context(&self.native_jim_object_context()?)?;
                return Ok(value);
            }
            return Err(ValueError::CommandProtocolUnavailable(
                "native namespace result producer",
            ));
        };
        let token = self.native_namespace_name_token(namespace)?;
        let recipe = protocol.recipe();
        let primary = recipe.result_primary(producer, token.lifecycle()).ok_or(
            ValueError::CommandProtocolUnavailable("native namespace result lifetime"),
        )?;
        if primary == Primary::String {
            return Value::from_native_string_cache(
                tcl_syntax::native_object::NativeObjectCacheSnapshot::String {
                    protocol: tcl_syntax::native_string::NativeStringProtocol::C(recipe.version()),
                    num_chars: None,
                    unicode: None,
                },
                dialect,
                Some((
                    token.full_name().as_bytes().into(),
                    tcl_syntax::native_string::NativeStringStorageIdentity::Allocated,
                )),
            );
        }
        let value = Value::from_native_string_bytes(token.full_name().as_bytes());
        if primary == Primary::NamespaceName {
            value.install_native_namespace_name_cache(
                Cache::resolved(recipe.version(), token, None),
                dialect,
            )?;
        }
        Ok(value)
    }

    pub(crate) fn native_namespace_token_has_owner(&self, namespace: NsId) -> bool {
        let world = self.name_world.borrow();
        let Some(path) = world.ns_arena.get(namespace.0 as usize) else {
            return false;
        };
        if self.actual_native_name_protocol()
            == Some(tcl_syntax::naming::NativeNameProtocol::Jim084)
        {
            // Jim publishes an original namespace object holder, independently
            // of C namespace tree registration. NsId births are never reused.
            return world.is_live() && world.jim_namespace_objects.contains_key(&namespace);
        }
        world.is_live()
            && ((world.namespaces.contains(path) && world.ns_intern.get(path) == Some(&namespace))
                || world.dying_namespaces.contains(&namespace)
                || world.ns_deferral.owners.contains_key(&namespace)
                || world.ns_deferral.retained.contains_key(&namespace))
    }

    pub(crate) fn native_namespace_name_token(&self, namespace: NsId) -> Result<Token, ValueError> {
        let protocol = self
            .actual_native_invocation_dialect()
            .native_namespace_name_protocol()
            .ok_or(ValueError::CommandProtocolUnavailable(
                "native namespace-name token issuer",
            ))?;
        let _recipe = protocol.recipe();
        {
            let world = self.name_world.borrow();
            if !world.is_live() || world.ns_arena.get(namespace.0 as usize).is_none() {
                return Err(ValueError::CommandProtocolUnavailable(
                    "native namespace incarnation",
                ));
            }
            if let Some(token) = world.namespace_name_tokens.get(&namespace) {
                return Ok(token.clone());
            }
        }
        if !self.native_namespace_token_has_owner(namespace) {
            return Err(ValueError::CommandProtocolUnavailable(
                "reserved namespace token has no native owner",
            ));
        }
        if self.ns_path(namespace).as_segments().iter().any(|segment| {
            segment.as_bytes().contains(&0) || tcl_syntax::naming::is_qualified(segment.as_bytes())
        }) {
            return Err(ValueError::CommandProtocolUnavailable(
                "constructed namespace component has no native C spelling",
            ));
        }
        let fullname = Namespaces::name_bytes(self, namespace);
        let (owner, interpreter) = self.native_object_bridge_identity();
        let mut world = self.name_world.borrow_mut();
        let token = Token::new(
            NativeInterpreterIdentity { owner, interpreter },
            u64::from(namespace.0),
            fullname.into(),
            world
                .physical_namespace_parent(namespace)
                .map(|parent| u64::from(parent.0)),
        );
        if world.dying_namespaces.contains(&namespace) {
            token.mark_dying();
        } else if world.dead_namespaces.contains(&namespace) {
            if world.ns_deferral.retained.contains_key(&namespace) {
                token.mark_dying();
                token.detach_parent();
            } else if !world.ns_deferral.owners.contains_key(&namespace) {
                token.mark_dead();
            }
        }
        world.namespace_name_tokens.insert(namespace, token.clone());
        Ok(token)
    }

    pub(crate) fn begin_native_namespace_name_retirement(&self, namespace: NsId, detached: bool) {
        if let Ok(token) = self.native_namespace_name_token(namespace) {
            token.mark_dying();
            if detached {
                token.detach_parent();
            }
        }
    }

    pub(crate) fn finish_native_namespace_name_retirement(
        &self,
        namespace: NsId,
        global_reset: bool,
    ) {
        if let Some(token) = self
            .name_world
            .borrow()
            .namespace_name_tokens
            .get(&namespace)
        {
            if global_reset {
                let _restored = token.restore_after_global_reset();
            } else {
                token.mark_dead();
            }
        }
    }

    fn current_original_namespace_cache(
        &mut self,
        original: &Value,
        recipe: tcl_syntax::native_namespace_name::NativeNamespaceNameRecipe,
        interpreter: NativeInterpreterIdentity,
        reference: &Token,
        entered: &OriginalLookup,
    ) -> Result<Option<NsId>, CmdError> {
        if let Some(cache) = original.native_namespace_name_cache() {
            if cache.version() != recipe.version() {
                return Err(ValueError::CommandProtocolUnavailable(
                    "native namespace-name descriptor origin",
                )
                .into());
            }
            if cache.is_current(recipe, interpreter, reference)
                && let Some(target) = cache.namespace()
            {
                let namespace = NsId(u32::try_from(target.token()).map_err(|_| {
                    ValueError::CommandProtocolUnavailable("native namespace token width")
                })?);
                if self
                    .name_world
                    .borrow()
                    .namespace_name_tokens
                    .get(&namespace)
                    .is_some_and(|actual| actual.same_token(target))
                {
                    return Ok(Some(namespace));
                }
            }
            if !recipe.missing_installs_unresolved() {
                let resident = original.resident_string_bytes();
                original.retire_native_namespace_name_cache();
                entered.check(self)?;
                if resident.is_none() {
                    return Err(ValueError::CommandProtocolUnavailable(
                        "retired namespace-name resident storage",
                    )
                    .into());
                }
            }
        }
        Ok(None)
    }

    fn install_original_resolved_namespace_cache(
        &mut self,
        original: &Value,
        dialect: tcl_native_model::InvocationDialect,
        entered: &OriginalLookup,
        namespace: NsId,
        target: Token,
        reference: Option<Token>,
    ) -> Result<(), CmdError> {
        let recipe = dialect
            .native_namespace_name_protocol()
            .ok_or(ValueError::CommandProtocolUnavailable(
                "native namespace-name object issuer",
            ))?
            .recipe();
        let selected_target = QueryNamespace::capture(self, namespace)?;
        let target_lifecycle = target.lifecycle();
        let target_observation = target.clone();
        let reached = original.install_native_namespace_name_cache_checked(
            Cache::resolved(recipe.version(), target, reference),
            dialect,
            &mut || {
                entered.check(self)?;
                let current = selected_target.current(self)
                    && target_observation.lifecycle() == target_lifecycle
                    && self
                        .name_world
                        .borrow()
                        .namespace_name_tokens
                        .get(&namespace)
                        .is_some_and(|actual| actual.same_token(&target_observation));
                entered.require(self, current, "original namespace lookup target")
            },
        );
        entered.check(self)?;
        reached?;
        Ok(())
    }

    pub(crate) fn native_namespace_object_lookup(
        &mut self,
        original: &Value,
    ) -> Result<Option<NsId>, CmdError> {
        let current = self.current_ns_id();
        let entered = OriginalLookup::enter(self, current, original)?;
        let reached: Result<Option<NsId>, CmdError> = (|| {
            let dialect = self.native_invocation_dialect();
            let Some(protocol) = dialect.native_namespace_name_protocol() else {
                if original.native_namespace_name_cache().is_some() {
                    return Err(ValueError::CommandProtocolUnavailable(
                        "native namespace-name object issuer",
                    )
                    .into());
                }
                let bytes = entered.read(self)?;
                return Namespaces::find_namespace_bytes_checked(self, current, &bytes)
                    .map_err(Into::into);
            };
            let recipe = protocol.recipe();
            let names =
                dialect
                    .native_name_protocol()
                    .ok_or(ValueError::CommandProtocolUnavailable(
                        "native namespace-name input protocol",
                    ))?;
            let context_path = self
                .name_world
                .borrow()
                .ns_arena
                .get(current.0 as usize)
                .cloned()
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "native namespace-name input context",
                ))?;
            let context = tcl_syntax::naming::NativeNameContext::new(&context_path);
            let mut bytes = if recipe.absolute_references_global() {
                Some(entered.read(self)?)
            } else {
                None
            };
            let reference_ns = if let Some(bytes) = &bytes {
                let selected = names.namespace_address_input(context, bytes).map_err(|_| {
                    ValueError::CommandProtocolUnavailable("native namespace-name input extent")
                })?;
                if selected.qualification() == tcl_syntax::naming::NativeNameQualification::Absolute
                {
                    ROOT_NS
                } else {
                    current
                }
            } else {
                current
            };
            let reference = self.native_namespace_name_token(reference_ns)?;
            let interpreter = reference.interpreter();
            if let Some(namespace) = self.current_original_namespace_cache(
                original,
                recipe,
                interpreter,
                &reference,
                &entered,
            )? {
                return Ok(Some(namespace));
            }
            if bytes.is_none() {
                bytes = Some(entered.read(self)?);
            }
            let bytes = bytes.expect("original namespace string was materialised");
            let input = names
                .namespace_address_input(context, &bytes)
                .map_err(|_| {
                    ValueError::CommandProtocolUnavailable("native namespace-name input extent")
                })?;
            let absolute =
                input.qualification() == tcl_syntax::naming::NativeNameQualification::Absolute;
            let selected = Namespaces::find_namespace_bytes_checked(self, reference_ns, &bytes)?
                .map(|namespace| {
                    self.native_namespace_name_token(namespace)
                        .map(|target| (namespace, target))
                })
                .transpose()?
                .filter(|(_, target)| recipe.permits_target(target.lifecycle()));
            let namespace = selected.as_ref().map(|(namespace, _)| *namespace);
            if let Some((namespace, target)) = selected {
                let reference =
                    (!absolute || recipe.absolute_references_global()).then_some(reference);
                self.install_original_resolved_namespace_cache(
                    original, dialect, &entered, namespace, target, reference,
                )?;
            } else if recipe.missing_installs_unresolved() {
                let reached = original.install_native_namespace_name_cache_checked(
                    Cache::unresolved(interpreter),
                    dialect,
                    &mut || entered.check(self),
                );
                entered.check(self)?;
                reached?;
            }
            Ok(namespace)
        })();
        entered.finish(self, reached)
    }
}

impl tcl_cmd_core::namespace::NamespaceObjectBackend for Vm {
    fn current_namespace_object(&mut self) -> Result<Value, ValueError> {
        self.native_namespace_result_object(self.current_ns_id(), Producer::Current)
    }
    fn produce_namespace_object(
        &mut self,
        namespace: NsId,
        producer: Producer,
    ) -> Result<Value, ValueError> {
        self.native_namespace_result_object(namespace, producer)
    }
}

impl tcl_cmd_core::namespace::NamespaceDeleteBackend for Vm {
    fn delete_selected_namespace(&mut self, namespace: NsId) -> Result<(), ValueError> {
        if !self.native_namespace_token_has_owner(namespace) {
            return Err(ValueError::CommandProtocolUnavailable(
                "selected namespace retirement owner",
            ));
        }
        self.bump_cmd_epoch();
        self.invalidate_compiled_command_semantics();
        self.invalidate_guard_domain(super::GuardDomain::Namespace);
        self.delete_namespace_token(namespace, namespace == ROOT_NS);
        if self.execution_refusal.is_some() {
            return Err(ValueError::CommandProtocolUnavailable(
                "namespace retirement host boundary",
            ));
        }
        Ok(())
    }
}
