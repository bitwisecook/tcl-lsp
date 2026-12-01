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

//! Exact runtime variable operands. Source compiler operands have an independent purpose.

use super::{
    CellGeneration, CellIdentity, CellOwner, Index, Place, PlaceKind, ResolveContext,
    bind_cell_identity, bind_scalar_receiver, cell_key, project_access, resolve_name_alias,
};
use tcl_core_types::ByteNamespacePath;
use tcl_registry::{CommandRegistry, TraceOperation};
use tcl_syntax::naming::{
    NativeNameContext, NativeNameProtocol, NativeVariableInputForm, NativeVariableRootGeometry,
};

/// Select an authentic readonly naming input through runtime lookup. Complete
/// original words and produced values remain distinct provenance categories.
pub(crate) fn resolve_original_name_input(
    input: &crate::signature_scan::scope::SignatureSourceNameInput,
    context: &ResolveContext,
    registry: &CommandRegistry,
    whole_array: bool,
    operation: TraceOperation,
) -> Place {
    if !input.is_current(context) {
        return tcl_names::place::unknown_top();
    }
    resolve_evaluated_variable_input(
        NativeVariableInputForm::Combined(input.bytes()),
        context,
        whole_array,
        registry,
        operation,
    )
}

/// Resolve independently produced separate root/index inputs. The index is not
/// encoded from a display String or coerced into an original source word.
pub(crate) fn resolve_original_element_inputs(
    root: &crate::signature_scan::scope::SignatureSourceNameInput,
    element: &crate::signature_scan::scope::SignatureSourceNameInput,
    context: &ResolveContext,
    registry: &CommandRegistry,
    operation: TraceOperation,
) -> Place {
    if root.policy() != element.policy()
        || !root.is_current(context)
        || !element.is_current(context)
    {
        return tcl_names::place::unknown_top();
    }
    resolve_evaluated_variable_input(
        NativeVariableInputForm::Separate {
            root: root.bytes(),
            element: Some(element.bytes()),
        },
        context,
        false,
        registry,
        operation,
    )
}

/// Resolve an already evaluated counted runtime name through its retained recipe.
/// This selects cells and applicable observers; it issues no compiler-local,
/// object-header, native frame, or guaranteed-completion certificate.
/// Missing recipe/namespace currency and conflicting dialects remain unknown.
#[must_use]
pub fn resolve_evaluated_variable_input(
    input: NativeVariableInputForm<'_>,
    context: &ResolveContext,
    whole_array: bool,
    registry: &CommandRegistry,
    operation: TraceOperation,
) -> Place {
    let Some(policy) = context
        .execution_name_policy
        .and_then(tcl_syntax::naming::ExecutionNamePolicy::native_recipe)
    else {
        return tcl_names::place::unknown_top();
    };
    let protocol = policy.recipe();
    if context.invocation_dialect.and_then(|dialect| {
        dialect.native_name_protocol().or_else(|| {
            dialect
                .authored_name_policy()
                .map(tcl_syntax::naming::NamePolicyProtocol::recipe)
        })
    }) != Some(protocol)
        || context
            .namespace_name_protocol
            .is_some_and(|selected| selected != protocol)
        || context.observed_variable_storage_unavailable()
    {
        return tcl_names::place::unknown_top();
    }
    let selected = match input {
        NativeVariableInputForm::Combined(bytes) => protocol.combined_variable_input(bytes),
        NativeVariableInputForm::Separate { root, element } => {
            let parsed = match protocol {
                NativeNameProtocol::C(version) => {
                    tcl_syntax::native_variable_name::NativeVariableNameProtocol::for_tcl_version(
                        version,
                    )
                    .parsed_array_parts(root)
                    .is_some()
                }
                NativeNameProtocol::Jim084 => {
                    protocol.combined_variable_input(root).element().is_some()
                }
            };
            if parsed {
                if element.is_some() {
                    return tcl_names::place::unknown_top();
                }
                protocol.combined_variable_input(root)
            } else {
                protocol.separate_variable_input(root, element)
            }
        }
    };
    let mut place = exact_root(selected.root().selected(), context, registry, protocol);
    if place.kind == PlaceKind::Unknown {
        return place;
    }
    if let Some(element) = selected.element() {
        if whole_array || place.index.is_some() {
            return tcl_names::place::unknown_top();
        }
        place.kind = PlaceKind::ArrayElem;
        place.index = Some(Index::literal(element.selected()));
    } else if whole_array {
        if place.index.is_some() {
            return tcl_names::place::unknown_top();
        }
        place.kind = PlaceKind::ArrayWhole;
    }
    project_access(place, context, operation)
}

/// Resolve a direct runtime alias destination without following an older link.
/// The caller owns the materialised operand and selected alias grammar.
pub(crate) fn resolve_original_alias_destination_bytes(
    bytes: &[u8],
    context: &ResolveContext,
    registry: &CommandRegistry,
) -> Place {
    let mut direct = context.clone();
    direct.raw_bindings = crate::raw_binding::RawBindingArena::default();
    direct.alias_bindings.clear();
    direct.namespace_alias_bindings.clear();
    direct.name_alias_bindings.clear();
    direct.namespace_name_alias_bindings.clear();
    direct.globals.clear();
    direct.ns_vars.clear();
    direct.upvar_aliases.clear();
    direct.instance_vars.clear();
    direct.original_receiver_variable_candidates = None;
    direct.unknown_bindings.clear();
    direct.dynamic_bindings = false;
    // Namespace alias creation never uses the ordinary global fallback.
    let Some(policy) = direct
        .execution_name_policy
        .and_then(tcl_syntax::naming::ExecutionNamePolicy::native_recipe)
    else {
        return tcl_names::place::unknown_top();
    };
    let parsed = policy.recipe().combined_variable_input(bytes);
    if !policy.recipe().is_jim084()
        && (direct.namespace_scope()
            || parsed.root().qualification()
                != tcl_syntax::naming::NativeNameQualification::Unqualified)
    {
        let Some(namespace) = direct.namespace_identity.as_ref() else {
            return tcl_names::place::unknown_top();
        };
        return resolve_original_namespace_variable_bytes(
            bytes, namespace, &direct, registry, true,
        );
    }
    let mut slot = resolve_evaluated_variable_input(
        NativeVariableInputForm::Combined(bytes),
        &direct,
        false,
        registry,
        TraceOperation::Read,
    );
    slot.observed = false;
    slot
}

/// A namespace variable operand selects an independently retained table. The
/// combined-name parser and index projection remain the runtime naming owner.
pub(crate) fn resolve_original_namespace_variable_bytes(
    bytes: &[u8],
    namespace: &tcl_names::namespace::SourceNamespaceKey,
    context: &ResolveContext,
    registry: &CommandRegistry,
    destination: bool,
) -> Place {
    let Some(policy) = context
        .execution_name_policy
        .and_then(tcl_syntax::naming::ExecutionNamePolicy::native_recipe)
    else {
        return tcl_names::place::unknown_top();
    };
    let protocol = policy.recipe();
    if context.invocation_dialect.and_then(|dialect| {
        dialect.native_name_protocol().or_else(|| {
            dialect
                .authored_name_policy()
                .map(tcl_syntax::naming::NamePolicyProtocol::recipe)
        })
    }) != Some(protocol)
        || !context.namespace_identities.contains(namespace)
        || context.observed_variable_storage_unavailable()
    {
        return tcl_names::place::unknown_top();
    }
    let parsed = protocol.combined_variable_input(bytes);
    let mut bound = context.namespace_place_bytes_in_identity(
        parsed.root().selected(),
        namespace,
        false,
        protocol,
    );
    if bound.kind == PlaceKind::Unknown {
        return bound;
    }
    bind_cell_identity(&mut bound, context);
    let key = cell_key(&bound);
    if !destination {
        if context.unknown_bindings.contains(&key) {
            return tcl_names::place::unknown_top();
        }
        if let Some(raw) = context.raw_bindings.bindings.get(&key) {
            bound = context.raw_bindings.resolve(raw, context, registry);
        } else if let Some(alias) = context
            .namespace_name_alias_bindings
            .get(&key)
            .or_else(|| context.name_alias_bindings.get(&key))
        {
            bound = resolve_name_alias(alias, context);
        } else if let Some(alias) = context
            .namespace_alias_bindings
            .get(&key)
            .or_else(|| context.alias_bindings.get(&key))
        {
            bound = alias.clone();
        }
    }
    if let Some(index) = parsed.element() {
        if bound.index.is_some() {
            return tcl_names::place::unknown_top();
        }
        bound.kind = PlaceKind::ArrayElem;
        bound.index = Some(Index::literal(index.selected()));
    }
    if destination {
        bound.observed = false;
        bound
    } else {
        project_access(bound, context, TraceOperation::Read)
    }
}

/// A compiler-selected primary keeps its full counted declaration key. Its
/// local owner remains the independently entered activation, never an LVT token.
pub(crate) fn resolve_original_compiled_variable(
    name: &[u8],
    index: Option<&[u8]>,
    lookup: tcl_syntax::naming::NativeCompiledVariableLookup,
    compiler: tcl_syntax::naming::NativeCompiledVariableProtocol,
    context: &ResolveContext,
    registry: &CommandRegistry,
    operation: TraceOperation,
) -> Place {
    use tcl_syntax::naming::NativeCompiledVariableLookup;
    if !compiled_policy_matches(compiler, context) {
        return tcl_names::place::unknown_top();
    }
    if lookup == NativeCompiledVariableLookup::DynamicName {
        return resolve_evaluated_variable_input(
            NativeVariableInputForm::Separate {
                root: name,
                element: index,
            },
            context,
            false,
            registry,
            operation,
        );
    }
    let Some(primary) = original_compiled_variable_primary(name, lookup, compiler, context) else {
        return tcl_names::place::unknown_top();
    };
    resolve_compiled_local_primary(primary.as_bytes(), index, context, registry, operation)
}

fn compiled_policy_matches(
    compiler: tcl_syntax::naming::NativeCompiledVariableProtocol,
    context: &ResolveContext,
) -> bool {
    use tcl_syntax::naming::NativeCompiledVariableRecipe;
    let Some(policy) = context
        .execution_name_policy
        .and_then(tcl_syntax::naming::ExecutionNamePolicy::native_recipe)
    else {
        return false;
    };
    !(!matches!((compiler.recipe(), policy.recipe()),
        (NativeCompiledVariableRecipe::C(left), NativeNameProtocol::C(right)) if left == right)
        && !matches!(
            (compiler.recipe(), policy.recipe()),
            (
                NativeCompiledVariableRecipe::Jim084,
                NativeNameProtocol::Jim084
            )
        ))
}

/// Consume a primary issued only from a complete original compiler inventory.
/// Runtime resolver, observer and exact-cell lifetime gates remain independent.
pub(crate) fn resolve_original_compiled_primary(
    primary: &crate::command_binding::original_variable_compilation::OriginalCompiledVariablePrimary,
    index: Option<&[u8]>,
    context: &ResolveContext,
    registry: &CommandRegistry,
    operation: TraceOperation,
) -> Place {
    if !compiled_policy_matches(primary.compiler(), context) {
        return tcl_names::place::unknown_top();
    }
    resolve_compiled_local_primary(primary.bytes(), index, context, registry, operation)
}

fn resolve_compiled_local_primary(
    primary: &[u8],
    index: Option<&[u8]>,
    context: &ResolveContext,
    registry: &CommandRegistry,
    operation: TraceOperation,
) -> Place {
    let Some(activation) = context.activation.as_ref() else {
        return tcl_names::place::unknown_top();
    };
    if context.dynamic_bindings {
        return tcl_names::place::unknown_top();
    }
    let mut bound = tcl_names::place::scalar(
        std::str::from_utf8(primary).unwrap_or_default(),
        tcl_names::place::LOCAL_NS,
        false,
    );
    bound.cell = Some(CellIdentity {
        owner: CellOwner::Activation(activation.clone()),
        name: primary.into(),
        generation: CellGeneration::Incoming,
        interpreter: context.interpreter.clone(),
        storage_domain: None,
        execution: context.execution,
    });
    bind_cell_identity(&mut bound, context);
    let key = cell_key(&bound);
    let authored = std::str::from_utf8(primary).ok();
    if context.unknown_bindings.contains(&key)
        || authored.is_some_and(|name| context.unknown_bindings.contains(name))
    {
        return tcl_names::place::unknown_top();
    }
    // These are explicitly authored declaration/link records. Their local
    // spelling is queried only after the independent compiler selected this
    // primary; it cannot choose or truncate a different compiled name.
    if let Some(raw) = context.raw_bindings.bindings.get(&key) {
        bound = context.raw_bindings.resolve(raw, context, registry);
    } else if let Some(alias) = context
        .namespace_name_alias_bindings
        .get(&key)
        .or_else(|| context.name_alias_bindings.get(&key))
        .or_else(|| authored.and_then(|name| context.name_alias_bindings.get(name)))
    {
        bound = resolve_name_alias(alias, context);
    } else if let Some(alias) = context
        .namespace_alias_bindings
        .get(&key)
        .or_else(|| context.alias_bindings.get(&key))
        .or_else(|| authored.and_then(|name| context.alias_bindings.get(name)))
    {
        bound = alias.clone();
    } else if let Some(selected) = context
        .original_receiver_variable_candidates
        .as_ref()
        .and_then(|candidates| {
            candidates.select(
                primary,
                tcl_syntax::naming::NativeOoVariableResolverPurpose::CompiledPrimary,
                context,
            )
        })
    {
        bound = selected;
    } else if let Some(name) = authored
        && (context.globals.contains(name)
            || context.ns_vars.contains(name)
            || context.instance_vars.contains(name)
            || context.upvar_aliases.contains_key(name))
    {
        bound = bind_scalar_receiver(name, context, Some(false), registry);
    }
    if let Some(index) = index {
        if bound.index.is_some() || bound.kind == PlaceKind::Unknown {
            return tcl_names::place::unknown_top();
        }
        bound.kind = PlaceKind::ArrayElem;
        bound.index = Some(Index::literal(index));
    }
    project_access(bound, context, operation)
}

/// An independently selected compiler local declaration denotes its direct
/// activation slot before existing aliases are followed. This names the slot
/// only; contents, observers and successful link installation remain separate.
pub(crate) fn original_compiled_local_destination(
    primary: &tcl_core_types::NameBytes,
    context: &ResolveContext,
) -> Place {
    let Some(activation) = context.activation.as_ref() else {
        return tcl_names::place::unknown_top();
    };
    if context.selected_frame.is_some() {
        return tcl_names::place::unknown_top();
    }
    let mut slot = tcl_names::place::scalar(
        primary.try_utf8().unwrap_or_default(),
        tcl_names::place::LOCAL_NS,
        false,
    );
    slot.cell = Some(CellIdentity {
        owner: CellOwner::Activation(activation.clone()),
        name: primary.clone(),
        generation: CellGeneration::Incoming,
        interpreter: context.interpreter.clone(),
        storage_domain: None,
        execution: context.execution,
    });
    bind_cell_identity(&mut slot, context);
    slot
}

pub(crate) fn original_compiled_variable_primary(
    name: &[u8],
    lookup: tcl_syntax::naming::NativeCompiledVariableLookup,
    compiler: tcl_syntax::naming::NativeCompiledVariableProtocol,
    context: &ResolveContext,
) -> Option<tcl_core_types::NameBytes> {
    context
        .original_formal_topology
        .as_ref()
        .and_then(|formals| formals.first_compiled_formal_name(name, compiler, false))
        .or_else(|| {
            (lookup == tcl_syntax::naming::NativeCompiledVariableLookup::CreateLocal
                && compiler.compiled_local_name_is_byte_unique(name))
            .then_some(name)
        })
        .map(Into::into)
}

pub(super) fn exact_root(
    root: &[u8],
    context: &ResolveContext,
    registry: &CommandRegistry,
    protocol: NativeNameProtocol,
) -> Place {
    // Explicit authored links and instance declarations remain checked text adapters.
    // Native/opaque keys continue below through exact cell ownership.
    let authored_bound = if let Ok(text) = std::str::from_utf8(root) {
        let bound = bind_scalar_receiver(text, context, Some(false), registry);
        if bound.kind != PlaceKind::Unknown && bound.cell.is_some() {
            Some(bound)
        } else {
            if context.unknown_bindings.contains(text) || context.dynamic_bindings {
                return tcl_names::place::unknown_top();
            }
            None
        }
    } else {
        None
    };
    let root_path = ByteNamespacePath::root();
    let namespace_path = context
        .namespace_identity
        .as_ref()
        .and_then(|key| key.exact_native_path())
        .unwrap_or(&root_path);
    let geometry = protocol.variable_root_geometry(NativeNameContext::new(namespace_path), root);
    let bound_was_selected = authored_bound.is_some();
    let mut bound = match authored_bound {
        Some(bound) => bound,
        None => exact_unbound_root(root, context, protocol, geometry),
    };
    if bound.kind == PlaceKind::Unknown {
        return bound;
    }
    if !bound_was_selected {
        bind_cell_identity(&mut bound, context);
    }
    let key = cell_key(&bound);
    if context.unknown_bindings.contains(&key) {
        return tcl_names::place::unknown_top();
    }
    if let Some(raw) = context.raw_bindings.bindings.get(&key) {
        return context.raw_bindings.resolve(raw, context, registry);
    }
    if let Some(alias) = context
        .namespace_name_alias_bindings
        .get(&key)
        .or_else(|| context.name_alias_bindings.get(&key))
    {
        return resolve_name_alias(alias, context);
    }
    if let Some(alias) = context
        .namespace_alias_bindings
        .get(&key)
        .or_else(|| context.alias_bindings.get(&key))
    {
        return alias.clone();
    }
    if bound.cell.as_ref().is_some_and(|cell| {
        matches!(&cell.owner, CellOwner::Activation(activation)
            if context.activation.as_ref() == Some(activation))
            && cell.name.as_bytes() == root
    }) && let Some(selected) = context
        .original_receiver_variable_candidates
        .as_ref()
        .and_then(|candidates| {
            candidates.select(
                root,
                tcl_syntax::naming::NativeOoVariableResolverPurpose::RuntimeRoot,
                context,
            )
        })
    {
        return selected;
    }
    bound
}

fn exact_unbound_root(
    root: &[u8],
    context: &ResolveContext,
    protocol: NativeNameProtocol,
    geometry: NativeVariableRootGeometry,
) -> Place {
    match geometry {
        NativeVariableRootGeometry::JimAbsolute(_)
        | NativeVariableRootGeometry::CNamespace { .. } => {
            let Some(namespace) = context.namespace_identity.as_ref() else {
                return tcl_names::place::unknown_top();
            };
            exact_namespace_root(root, namespace, context, protocol)
        }
        NativeVariableRootGeometry::Local(simple)
            if context.namespace_scope() && !protocol.is_jim084() || context.global_frame() =>
        {
            let Some(namespace) = context.namespace_identity.as_ref() else {
                return tcl_names::place::unknown_top();
            };
            exact_namespace_root(simple.as_bytes(), namespace, context, protocol)
        }
        NativeVariableRootGeometry::Local(simple) => {
            if context.dynamic_bindings {
                return tcl_names::place::unknown_top();
            }
            let Some(activation) = context.activation.as_ref() else {
                return tcl_names::place::unknown_top();
            };
            let mut bound = tcl_names::place::scalar(
                simple.try_utf8().unwrap_or_default(),
                tcl_names::place::LOCAL_NS,
                false,
            );
            bound.cell = Some(CellIdentity {
                owner: CellOwner::Activation(activation.clone()),
                name: simple,
                generation: CellGeneration::Incoming,
                interpreter: context.interpreter.clone(),
                storage_domain: None,
                execution: context.execution,
            });
            bound
        }
    }
}

fn exact_namespace_root(
    root: &[u8],
    namespace: &tcl_names::namespace::SourceNamespaceKey,
    context: &ResolveContext,
    protocol: NativeNameProtocol,
) -> Place {
    let current = context.namespace_place_bytes_in_identity(root, namespace, false, protocol);
    if current.kind == PlaceKind::Unknown
        || protocol.is_jim084()
        || context.global_frame()
        || protocol.variable_root_input(root).qualification()
            == tcl_syntax::naming::NativeNameQualification::Absolute
    {
        return current;
    }
    let Some(fallback) = context
        .invocation_dialect
        .and_then(|dialect| dialect.namespace_var_global_fallback)
    else {
        return tcl_names::place::unknown_top();
    };
    if !fallback
        || context
            .namespace_cells
            .present
            .contains(&cell_key(&current))
    {
        return current;
    }
    let Some(global_namespace) = context.root_namespace_identity() else {
        return tcl_names::place::unknown_top();
    };
    let global =
        context.namespace_place_bytes_in_identity(root, &global_namespace, false, protocol);
    if global.kind == PlaceKind::Unknown {
        return tcl_names::place::unknown_top();
    }
    if cell_key(&current) == cell_key(&global) {
        return current;
    }
    if context.namespace_cells.absent(&cell_key(&current))
        && context.namespace_cells.present.contains(&cell_key(&global))
    {
        return global;
    }
    if context.namespace_cells.absent(&cell_key(&global))
        && current.cell.as_ref().is_some_and(|cell| {
            matches!(&cell.owner, CellOwner::NamespaceIdentity(identity)
                if context.namespace_identities.contains(identity.as_ref()))
        })
    {
        return current;
    }
    tcl_names::place::unknown_top()
}
