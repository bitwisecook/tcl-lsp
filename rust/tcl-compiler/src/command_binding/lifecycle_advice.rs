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

//! Original declaration lifecycle semantics without entered execution authority.

use super::{SourceBodyPhase, SourceBodyPhaseReachability, SourceCommandBindings};
use crate::command_binding::ExecutedScriptWords;
use crate::command_binding::ir::CommandTokens;
use crate::command_binding::ir_facts::CommandTokensBinding;
use tcl_names::command::CommandAllocationSite;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourceScopedLifecycleAdvice {
    pub(crate) invocation: crate::registry_invocation::DeclarationLifecycleInvocation,
    pub(crate) loader: super::TrustedPackageLoader,
    site: CommandAllocationSite,
    frame: tcl_names::variable::VariableExecutionFrame,
    namespace: tcl_names::namespace::SourceNamespaceKey,
}

impl SourceCommandBindings {
    pub(crate) fn scoped_lifecycle_advice(
        tokens: &CommandTokens,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<SourceScopedLifecycleAdvice> {
        let binding = tokens.source_binding()?;
        if binding.runtime_reachability != super::SourceRuntimeReachability::Conditional {
            return None;
        }
        let site = binding.invocation_site()?;
        crate::registry_invocation::native_compiler_replay_source(tokens, site)?;
        let observations = super::declaration_layout::original_declaration_layouts(
            binding.declaration_layout_observations.as_deref()?,
        )?;
        let first = observations.clone().next()?;
        let super::declaration_layout::OriginalDiagnosticFrameEntry::Body(entry) =
            first.entry.as_ref()
        else {
            return None;
        };
        let namespace = entry.namespace_context()?;
        if !entry.owns_invocation(binding)
            || observations.clone().any(|observation| {
                observation.entry != first.entry
                    || &observation.namespace != namespace
                    || !observation.entry.owns_source(&site.source, site.offset)
            })
        {
            return None;
        }
        let state = &binding.lookup_state.as_ref()?.state;
        if state.has_opaque_domain()
            || state.source_step_observed()
            || state.source_execution_observed(None)
            || binding.entered_execution_observer.observed()
        {
            return None;
        }
        let invocation =
            crate::registry_invocation::declaration_lifecycle_invocation(registry, tokens)?;
        SourceScopedLifecycleAdvice::retained(invocation, state, site, entry.frame(), namespace)
    }
}

impl super::OriginalCompilationLookupAdvice {
    pub(super) fn scoped_declaration_lifecycle_advice(
        &self,
        tokens: &CommandTokens,
        registry: tcl_registry::facts::FactView<'_>,
        entry: &super::declaration_layout::OriginalDiagnosticFrameEntry,
    ) -> Option<SourceScopedLifecycleAdvice> {
        if !entry.owns_source(&self.site.source, self.site.offset)
            || entry.frame() != self.frame()
            || tokens
                .source_binding()
                .is_some_and(|binding| binding.entered_execution_observer.observed())
        {
            return None;
        }
        let invocation = crate::registry_invocation::DeclarationLifecycleInvocation::for_layout(
            registry, tokens, self,
        )?;
        SourceScopedLifecycleAdvice::retained(
            invocation,
            &self.snapshot.state,
            &self.site,
            entry.frame(),
            &self.namespace,
        )
    }
    pub(super) fn scoped_procedure_read_lifecycle_advice(
        &self,
        tokens: &CommandTokens,
        registry: tcl_registry::facts::FactView<'_>,
        entry: &super::declaration_preview::OriginalProcedureReadFlowEntry,
    ) -> Option<SourceScopedLifecycleAdvice> {
        if !entry.owns_source(&self.site.source, self.site.offset)
            || &entry.header.frame != self.frame()
            || tokens
                .source_binding()
                .is_some_and(|binding| binding.entered_execution_observer.observed())
        {
            return None;
        }
        let invocation = crate::registry_invocation::DeclarationLifecycleInvocation::for_layout(
            registry, tokens, self,
        )?;
        SourceScopedLifecycleAdvice::retained(
            invocation,
            &self.snapshot.state,
            &self.site,
            &entry.header.frame,
            &entry.header.namespace,
        )
    }
}

impl SourceScopedLifecycleAdvice {
    fn retained(
        invocation: crate::registry_invocation::DeclarationLifecycleInvocation,
        state: &super::ModuleCommandBindings,
        site: &CommandAllocationSite,
        frame: &tcl_names::variable::VariableExecutionFrame,
        namespace: &tcl_names::namespace::SourceNamespaceKey,
    ) -> Option<Self> {
        if state.has_opaque_domain()
            || state.source_step_observed()
            || state.source_execution_observed(None)
        {
            return None;
        }
        let provider = invocation.contract.provider;
        let loader = state.loaded_provider(provider.package)?;
        if loader.implementation_id != provider.implementation_id
            || !state.provider_surface_is_live(loader)
        {
            return None;
        }
        let rules = tcl_syntax::word_rules::WordValueRules::from_config(
            &tcl_lexer::LexerConfig::from_grammar(invocation.dialect.lexer_grammar),
        );
        let values = invocation.arguments.get(invocation.argument_offset..)?;
        if values
            .get(invocation.contract.leading_arguments)
            .and_then(Option::as_deref)
            .is_some_and(|first| first.starts_with('-'))
        {
            for index in (invocation.contract.leading_arguments..values.len()).step_by(2) {
                let option = values[index].as_deref()?;
                if !invocation
                    .contract
                    .supports_option(loader.version.as_deref(), option)
                    || (invocation.contract.list_valued_options.contains(&option)
                        && values
                            .get(index + 1)
                            .and_then(Option::as_deref)
                            .is_none_or(|value| rules.split_list(value).is_err()))
                {
                    return None;
                }
            }
        }
        let hooks = invocation
            .contract
            .required_absent_hooks(loader.version.as_deref());
        if !hooks
            .iter()
            .all(|hook| state.definitely_absent(hook, namespace))
        {
            return None;
        }
        Some(SourceScopedLifecycleAdvice {
            invocation,
            loader: loader.clone(),
            site: site.clone(),
            frame: frame.clone(),
            namespace: namespace.clone(),
        })
    }
}

pub(crate) enum ScopedLifecycleBodySource {
    Absent,
    Source(
        tcl_names::origin::ExecutedScriptSource,
        tcl_names::namespace::SourceNamespaceKey,
    ),
}

impl ScopedLifecycleBodySource {
    pub(crate) fn into_source(
        self,
    ) -> Option<(
        tcl_names::origin::ExecutedScriptSource,
        tcl_names::namespace::SourceNamespaceKey,
    )> {
        match self {
            Self::Absent => None,
            Self::Source(source, namespace) => Some((source, namespace)),
        }
    }
}

impl SourceScopedLifecycleAdvice {
    pub(crate) fn frame(&self) -> &tcl_names::variable::VariableExecutionFrame {
        &self.frame
    }

    pub(crate) fn reachability(
        &self,
        bindings: &SourceCommandBindings,
        phase: SourceBodyPhase,
    ) -> SourceBodyPhaseReachability {
        let Some(coverage) = bindings.lifecycle_coverage.get(&self.site) else {
            return SourceBodyPhaseReachability::Unknown;
        };
        let entries = coverage
            .iter()
            .filter(|entry| {
                entry.declaration_preview
                    && entry.frame == self.frame
                    && entry.namespace == self.namespace
            })
            .collect::<Vec<_>>();
        if entries.is_empty() || entries.iter().any(|entry| entry.entered.is_none()) {
            return SourceBodyPhaseReachability::Unknown;
        }
        let index = match phase {
            SourceBodyPhase::Setup => 0,
            SourceBodyPhase::Body => 1,
            SourceBodyPhase::Cleanup => 2,
        };
        if entries
            .iter()
            .filter_map(|entry| entry.entered)
            .any(|entered| entered[index])
        {
            SourceBodyPhaseReachability::MayEntered
        } else {
            SourceBodyPhaseReachability::NotEntered
        }
    }

    fn points<'a>(
        &'a self,
        bindings: &'a SourceCommandBindings,
        phase: SourceBodyPhase,
    ) -> impl Iterator<Item = &'a super::SourceBindingPoint> {
        bindings
            .phases
            .iter()
            .filter(move |point| {
                point.site == self.site.offset
                    && point.phase == phase
                    && point.point.declaration_preview
                    && point.point.state.current_source_origin.as_ref() == Some(&self.site.source)
                    && point.point.state.variable_frame == self.frame
                    && point.point.namespace_key == self.namespace
            })
            .map(|point| &point.point)
    }

    pub(crate) fn phase_binding(
        &self,
        bindings: &SourceCommandBindings,
        phase: SourceBodyPhase,
        command: &str,
    ) -> Option<super::SourceInvocationBinding> {
        let points = self.points(bindings, phase).collect::<Vec<_>>();
        let hooks = self
            .invocation
            .contract
            .required_absent_hooks(self.loader.version.as_deref());
        if points.is_empty()
            || points.iter().any(|point| {
                point.state.has_opaque_domain()
                    || !point.state.provider_surface_is_live(&self.loader)
                    || point.state.source_step_observed()
                    || point.state.source_execution_observed(None)
                    || !hooks
                        .iter()
                        .all(|hook| point.state.definitely_absent(hook, &point.namespace_key))
            })
        {
            return None;
        }
        // These are independently validated original declaration phase
        // points, not a command dispatch. Retain the conditional purpose
        // without granting argument completion or an entered target.
        let mut binding = SourceCommandBindings::query_points(command, points.into_iter());
        binding.runtime_reachability = super::SourceRuntimeReachability::Conditional;
        Some(binding)
    }

    pub(crate) fn body_source(
        &self,
        bindings: &SourceCommandBindings,
        operand: Option<tcl_registry::body_execution::BodyOperand>,
    ) -> Option<ScopedLifecycleBodySource> {
        let Some(operand) = operand else {
            return Some(ScopedLifecycleBodySource::Absent);
        };
        if operand.list_element.is_some() {
            return None;
        }
        let argument = operand
            .argument
            .checked_add(self.invocation.argument_offset)?;
        let original = (|| {
            let written = self.invocation.effective.written_argument(argument)?;
            let word = self.invocation.effective.words.get(argument + 1)?;
            let value = self.invocation.arguments.get(argument)?.as_deref()?;
            let source = tcl_names::origin::ExecutedScriptSource::from_word(
                self.site.clone(),
                written,
                word,
                value,
                tcl_lexer::LexerConfig::from_grammar(self.invocation.dialect.lexer_grammar),
            );
            matches!(
                source.mapping,
                tcl_names::origin::ExecutedScriptMapping::Contiguous { .. }
            )
            .then_some(source)
        })();
        let observations = bindings.entered_scripts.get(&self.site)?.get(&argument)?;
        let mut selected = None;
        for observation in observations {
            // Declaration observations retain source selection without an
            // entered frame. The independently checked phase owns the caller.
            let declared =
                observation.frame.is_none() && original.as_ref() == Some(&observation.source);
            if observation.frame.as_ref() != Some(&self.frame) && !declared {
                continue;
            }
            if selected
                .as_ref()
                .is_some_and(|source| source != &observation.source)
            {
                return None;
            }
            selected = Some(observation.source.clone());
        }
        Some(ScopedLifecycleBodySource::Source(
            selected?,
            self.namespace.clone(),
        ))
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn lifecycle_repeat_join_withdraws_conflicting_cell_generations() {
        use crate::var_resolve::ResolveContext;
        use tcl_names::place::CellGeneration;
        use tcl_names::variable::VariableCellKey;
        let key = VariableCellKey::Authored("x".to_owned());
        let mut head = ResolveContext::default();
        head.generations
            .insert(key.clone(), CellGeneration::After(10));
        let mut next = head.clone();
        next.generations
            .insert(key.clone(), CellGeneration::After(20));
        head.join(&next);
        assert_eq!(head.generations.get(&key), Some(&CellGeneration::Unknown));
        let fixed = head.clone();
        next.generations
            .insert(key.clone(), CellGeneration::After(30));
        head.join(&next);
        assert_eq!(head, fixed, "later lifetimes cannot restore a joined owner");
        head.join(&fixed);
        assert_eq!(head, fixed);
    }
}
