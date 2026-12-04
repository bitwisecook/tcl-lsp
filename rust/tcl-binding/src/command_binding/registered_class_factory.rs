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

//! Selected stock factory/support allocations, independent of source bodies.

use super::{
    ModuleCommandBindings, SourceCommandTarget, SourceExecutionContext, SourceNativeInvocation,
};
use tcl_registry::native_tcloo_bootstrap::{NativeClassFactoryGrammar, NativeClassFactoryRecipe};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct OriginalClassFactoryState {
    recipe: NativeClassFactoryRecipe,
    factory: SourceCommandTarget,
    support: Option<SourceCommandTarget>,
    native: Option<super::native_class_factory_roles::NativeClassFactoryState>,
}

impl OriginalClassFactoryState {
    pub(super) fn capture(
        native: SourceNativeInvocation<'_>,
        state: &ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> Option<Self> {
        let factory = native.target;
        if state.baseline.unknown_entry
            || state.has_opaque_domain()
            || !factory.registry_backed
            || factory.kind != tcl_names::command::BindingKind::Builtin
            || !factory.prepended.is_empty()
            || factory.implementation_generation != 0
            || factory.runtime_implementation_generation
                != state.runtime_implementation_generation(factory.identity.as_ref())
            || !state.retained_target_is_current(factory)
            || state.tainted_object_dispatch.contains("*")
            || state.tainted_object_dispatch.contains(&factory.command)
        {
            return None;
        }
        let dialect = state.baseline.dialect?;
        let recipe = context.registry.native_class_factory_recipe(
            factory.registry_identity()?,
            dialect,
            context.realm(),
        )?;
        if !state.default_construction_dependencies_hold(recipe.grammar()) {
            return None;
        }
        let (native_state, support) = if state.baseline.native_entry.is_some() {
            let selector = native
                .original_variable_operands
                .input(0, &state.source_variables)?;
            let (native, support) =
                super::native_class_factory_roles::NativeClassFactoryState::capture(
                    factory, selector, recipe, state,
                )?;
            (Some(native), support)
        } else {
            (
                None,
                match recipe.support() {
                    Some(support) => {
                        let root = state.source_root_namespace_key()?;
                        let policy = state.baseline.execution_name_policy?.native_recipe()?;
                        let raw = state.original_registry_metadata_target(
                            &root,
                            support.command(),
                            policy,
                        )?;
                        let target = SourceCommandTarget {
                            runtime_implementation_generation: state
                                .runtime_implementation_generation(raw.token.as_ref()),
                            command: raw.command,
                            prepended: raw.prepended,
                            original_prepended: None,
                            logical_original_prefix: None,
                            registry_backed: raw.registry_backed,
                            kind: raw.kind,
                            identity: raw.token,
                            implementation_generation: raw.implementation_generation,
                            implementation_allocation: raw.implementation_allocation,
                        };
                        if !(target.kind == tcl_names::command::BindingKind::Builtin
                            && target.registry_backed
                            && target.prepended.is_empty()
                            && target.implementation_generation == 0
                            && target.runtime_implementation_generation.is_none()
                            && target.registry_identity() == Some(support.command())
                            && state.retained_target_is_current(&target)
                            && !state.tainted_object_dispatch.contains(&target.command))
                        {
                            return None;
                        }
                        Some(target)
                    }
                    None => None,
                },
            )
        };
        Some(Self {
            recipe,
            factory: factory.clone(),
            support,
            native: native_state,
        })
    }

    pub(super) fn recipe(&self) -> NativeClassFactoryRecipe {
        self.recipe
    }

    pub(super) fn is_current(&self, state: &ModuleCommandBindings) -> bool {
        !state.has_opaque_domain()
            && self.native.is_some() == state.baseline.native_entry.is_some()
            && self
                .native
                .as_ref()
                .is_none_or(|native| native.is_current(state))
            && !state.tainted_object_dispatch.contains("*")
            && state.retained_target_is_current(&self.factory)
            && !state
                .tainted_object_dispatch
                .contains(&self.factory.command)
            && self.support.as_ref().is_none_or(|support| {
                state.retained_target_is_current(support)
                    && !state.tainted_object_dispatch.contains(&support.command)
                    && self.recipe.support().is_some_and(|recipe| {
                        recipe.own_constructor_absent() && recipe.own_destructor_absent()
                    })
            })
    }
}
