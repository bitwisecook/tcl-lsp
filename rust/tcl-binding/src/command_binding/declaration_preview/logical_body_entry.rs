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

//! Compiler visits of exact installed authored procedure recipes.

use super::DeclaredProcedureBody;
use crate::command_binding::{
    Arc, MayBinding, ModuleCommandBindings, SourceCommandBindings, SourceExecutionContext,
};
use tcl_names::command::{AllocationIncarnation, BindingKind, CommandAllocationSite};

pub(in crate::command_binding) struct OriginalLogicalBodyEntry {
    body: Arc<DeclaredProcedureBody>,
    target: crate::command_binding::ResolvedCommandTarget,
    input: tcl_model::input::ResolvedAnalysisInput,
    realm: tcl_dialect::model::InvocationRealm,
}

impl OriginalLogicalBodyEntry {
    fn capture(
        collector: &SourceCommandBindings,
        site: &CommandAllocationSite,
        incoming: &ModuleCommandBindings,
        config: tcl_lexer::LexerConfig,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<Self> {
        let input = incoming.logical_source_name_advice_input()?;
        if input.lexer_config() != config
            || incoming.baseline.native_entry.is_some()
            || incoming.baseline.unknown_entry
            || incoming.baseline.source_point_entry.is_some()
            || incoming.has_opaque_domain()
            || !incoming.command_observers.is_quiet()
        {
            return None;
        }
        let observations =
            crate::command_binding::declaration_layout::original_declaration_layouts(
                collector.declaration_layouts.get(site)?,
            )?;
        for observation in observations {
            if observation.snapshot.realm != incoming.baseline.invocation_realm
                || observation.config != config
                || observation
                    .snapshot
                    .state
                    .logical_source_name_advice_input()
                    != Some(input)
            {
                return None;
            }
        }
        let body = collector.original_declared_procedure_at(site, registry)?;
        if body.logical_name.is_none()
            || body.original_parameters.is_some()
            || !Arc::ptr_eq(&body.source.origin, &site.source)
            || !matches!(
                body.source.mapping,
                tcl_names::origin::ExecutedScriptMapping::Contiguous { .. }
            )
            || !incoming.namespaces.contains(&body.namespace)
        {
            return None;
        }
        let alternatives = incoming.binding_alternatives(&body.slot);
        let mut alternatives = alternatives.iter();
        let MayBinding::Target(target) = alternatives.next()? else {
            return None;
        };
        if alternatives.next().is_some()
            || target.kind != BindingKind::Proc
            || !target.terminal
            || target.registry_backed
            || !target.prepended.is_empty()
            || target.implementation_generation != site.offset
        {
            return None;
        }
        let allocation = target.implementation_allocation.as_ref()?;
        if allocation.incarnation != AllocationIncarnation::First
            || allocation.site.offset != site.offset
            || !Arc::ptr_eq(&allocation.site.source, &site.source)
            || allocation.namespace != body.namespace
            || target.token.is_none()
        {
            return None;
        }
        Some(Self {
            body: Arc::new(body),
            target: target.clone(),
            input: input.clone(),
            realm: incoming.baseline.invocation_realm,
        })
    }
}

impl SourceCommandBindings {
    pub(in crate::command_binding) fn analyse_logical_declared_body_entries(
        &mut self,
        incoming: &ModuleCommandBindings,
        config: tcl_lexer::LexerConfig,
        registry: tcl_registry::facts::FactView<'_>,
    ) {
        if self
            .original_completed_root_state
            .as_deref()
            .is_none_or(|world| !world.same_state(incoming))
        {
            return;
        }
        let entries = self
            .declaration_layouts
            .keys()
            .filter_map(|site| {
                OriginalLogicalBodyEntry::capture(self, site, incoming, config, registry)
            })
            .collect::<Vec<_>>();
        for entry in entries {
            self.walk_logical_declared_body_entry(&entry, incoming, config, registry);
        }
    }

    fn walk_logical_declared_body_entry(
        &mut self,
        entry: &OriginalLogicalBodyEntry,
        incoming: &ModuleCommandBindings,
        config: tcl_lexer::LexerConfig,
        registry: tcl_registry::facts::FactView<'_>,
    ) {
        let input = &entry.input;
        let Some(options) =
            crate::command_binding::SourceAnalysisOptions::for_logical_source(input)
        else {
            return;
        };
        let Ok(source) = entry.body.source.try_text() else {
            return;
        };
        let Some(namespace) = entry.body.namespace.display() else {
            return;
        };
        let implementation = crate::command_binding::DeferredImplementationId {
            command: entry
                .target
                .token
                .as_ref()
                .expect("captured actual token")
                .origin
                .clone(),
            generation: entry.target.implementation_generation,
            allocation: entry.target.implementation_allocation.clone(),
        };
        if !self.active_calls.insert(implementation.clone()) {
            return;
        }
        let mut branch = crate::command_binding::boxed_source_branch(incoming);
        branch.current_source_origin = Some(Arc::clone(&entry.body.source.origin));
        branch.variable_frame = entry.body.frame.clone();
        branch.source_variables = Arc::new(
            branch
                .source_variables
                .in_frame(&entry.body.frame)
                .with_namespace_identity(entry.body.namespace.clone()),
        );
        let variables = Arc::make_mut(&mut branch.source_variables);
        variables.widen_deferred_namespace_inputs();
        for parameter in &entry.body.parameters {
            variables.bind_unknown_incoming(&parameter.name, registry);
        }
        let mut context = crate::command_binding::root_source_execution_context(
            &entry.body.frame,
            &namespace,
            &entry.body.namespace,
            config,
            registry,
            options,
            tcl_lexer::SourceSegmentationPurpose::NestedScript,
        );
        context.control = context.control.with_realm(entry.realm);
        context.original_logical_body = Some(entry);
        // Body completions remain separate from the document continuation.
        let _outcomes = self.walk_source(source, entry.body.source.base(), &mut branch, &context);
        self.active_calls.remove(&implementation);
    }
}

pub(in crate::command_binding) fn current_entry(
    state: &ModuleCommandBindings,
    context: &SourceExecutionContext<'_>,
    offset: u32,
) -> Option<Arc<DeclaredProcedureBody>> {
    let entry = context.original_logical_body?;
    let body = &entry.body;
    let input = state.logical_source_name_advice_input()?;
    if input != &entry.input
        || context.realm() != entry.realm
        || state.baseline.invocation_realm != entry.realm
        || context.body_entry() != crate::command_binding::SourceBodyEntryPurpose::Selected
        || state.baseline.native_entry.is_some()
        || input.lexer_config() != context.config
        || state.variable_frame != body.frame
        || context.frame != &body.frame
        || context.namespace_identity() != body.namespace
        || !SourceCommandBindings::context_owns_frame(
            &state.source_variables,
            &body.frame,
            Some(&body.namespace),
        )
    {
        return None;
    }
    let origin = state.current_source_origin.as_ref()?;
    let start = body.source.base();
    let end = start.checked_add(u32::try_from(body.source.text.bytes().len()).ok()?)?;
    (Arc::ptr_eq(origin, &body.source.origin) && start <= offset && offset < end)
        .then(|| Arc::clone(body))
}
