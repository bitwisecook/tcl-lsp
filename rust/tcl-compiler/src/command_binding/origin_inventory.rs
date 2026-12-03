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

//! Exact point inventories for evaluated script source instances.

use super::{Arc, SourceBindingPoint, SourceCommandBindings, SourceInvocationBinding};
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::command_binding::ir_facts::ModuleBinding;
use tcl_names::command::CommandAllocationSite;
use tcl_names::origin::{ExecutedScriptSource, SourceOriginId};

/// Purpose retained by the original source binding or module entry. Execution
/// means a supplied Native entry owns the request, including unsupported naming
/// purposes; it grants no dispatch, handler entry, compilation or trace absence.
/// Logical and Standalone retain their own explicitly selected source models.
/// `AuthoredSimulation` retains a selected software naming policy for model source
/// advice only; it supplies no Native entry, dispatch or trace-absence owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub enum OriginalInvocationSourcePurpose {
    Execution,
    Logical,
    Standalone,
    AuthoredSimulation,
}

impl OriginalInvocationSourcePurpose {
    // The complete input/registry/source geometry is checked by the actual
    // state or module owner before this pure authority projection. A dialect,
    // raw source flag or absent Native entry cannot select this policy.
    fn from_authored_simulation_policy(
        policy: Option<tcl_syntax::naming::ExecutionNamePolicy>,
    ) -> Option<Self> {
        (policy?.native_recipe()?.authority()
            == tcl_syntax::naming::NamePolicyAuthority::AuthoredSimulation)
            .then_some(Self::AuthoredSimulation)
    }
}

/// Source selection and entered activation are separate obligations. Deferred
/// declarations retain the same source mapping without an execution owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EnteredScriptObservation {
    pub source: ExecutedScriptSource,
    pub frame: Option<tcl_names::variable::VariableExecutionFrame>,
    pub namespace: Option<tcl_names::namespace::SourceNamespaceKey>,
    pub receiver_context:
        Option<Arc<super::original_receiver_body_context::OriginalReceiverBodyContext>>,
    /// Namespace of the invoking command for a body that runs in that same
    /// frame but whose entry is conditional (a loop that may not iterate).
    /// It names where the body would run, never that it ran.
    pub conditional_namespace: Option<tcl_names::namespace::SourceNamespaceKey>,
}

impl SourceInvocationBinding {
    /// Join the request to this complete original vector before reading the
    /// purpose retained at its actual point. A raw input's Logical naming flag
    /// cannot replace a supplied Native entry, including Jim without a name
    /// protocol. Missing retained purposes decline without profile inference.
    pub(crate) fn original_invocation_source_purpose(
        &self,
        tokens: &crate::command_binding::ir::CommandTokens,
        metadata: crate::registry_invocation::InvocationMetadataContext<'_>,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<OriginalInvocationSourcePurpose> {
        if !metadata.matches_registry(registry) || tokens.source_binding() != Some(self) {
            return None;
        }
        let original_input = if let Some(input) = metadata.source_analysis_input() {
            self.original_invocation_metadata_for_input(tokens, input, registry)?
                .source_analysis_input()
        } else {
            metadata.is_standalone().then_some(())?;
            self.original_invocation_metadata_for_owner(
                tokens,
                &crate::registry_invocation::OwnedInvocationMetadataContext::Standalone,
                registry,
            )
            .ok()?;
            None
        };
        let declaration = if self.lookup_state.is_none() {
            Some(
                self.declaration_operand_layout_advice(tokens)
                    .or_else(|| self.original_compilation_lookup_advice(tokens))?,
            )
        } else {
            None
        };
        let state = self
            .lookup_state
            .as_ref()
            .map(|point| &point.state)
            .or_else(|| declaration.as_ref().map(|advice| &advice.snapshot.state))?;
        // A site the walk never entered knows its frame only from the
        // declaration advice, which states the declared body's own frame.
        let frame_from_advice = declaration.is_some()
            && self.variable_frame == tcl_names::variable::VariableExecutionFrame::Unknown;
        if state.current_source_origin.as_ref() != Some(&self.invocation_site()?.source)
            || (state.variable_frame != self.variable_frame && !frame_from_advice)
        {
            return None;
        }
        if original_input.is_some()
            && declaration
                .as_ref()
                .is_some_and(|advice| !advice.closed_logical_source_lookup())
            && state.baseline.native_entry.is_none()
        {
            return None;
        }
        state.retained_original_source_purpose(metadata, registry)
    }

    /// Original, static declaration-name operand whose complete original argv
    /// evaluation is retained. This supplies no handler or dispatch authority.
    pub(crate) fn original_completed_static_declaration_name(
        &self,
        tokens: &crate::command_binding::ir::CommandTokens,
    ) -> bool {
        use crate::signature_scan::scope::SignatureSourceNameInput;
        use tcl_source::words::WordExpr;
        use tcl_source::words::WordPart;
        self.original_argument_completion.is_normal()
            && matches!(tokens.words().get(1), Some(WordExpr::Template { parts, rejected: None, .. }) if !parts.is_empty() && parts.iter().all(|part| matches!(part, WordPart::Text { .. })))
            && matches!(
                self.original_written_name_input(tokens, 1),
                Some(SignatureSourceNameInput::OriginalWord(_))
            )
    }

    /// Source instance owning this immutable execution point.
    #[must_use]
    pub fn source_origin(&self) -> Option<&Arc<SourceOriginId>> {
        self.lookup_state
            .as_ref()
            .or(self.compiler_lookup_state.as_ref())?
            .state
            .current_source_origin
            .as_ref()
    }

    /// Exact original invocation owner and offset, independent of a lowered
    /// unit's relative spans. This supplies location only, never dispatch proof.
    #[must_use]
    pub fn invocation_site(&self) -> Option<&CommandAllocationSite> {
        self.dispatch_site.as_ref().or_else(|| {
            self.original_written_words
                .as_deref()
                .map(super::original_name_value::OriginalWrittenSourceWords::site)
        })
    }

    /// Positive observation evidence from the retained point, even when it
    /// has no native dispatch receipt.
    pub(crate) fn entered_execution_may_be_observed(&self) -> bool {
        self.entered_execution_observer.observed()
    }

    /// Actual runtime binding evidence excludes execution observers on this token.
    #[must_use]
    pub fn unobserved_native_dispatch(&self) -> bool {
        if self.entered_execution_observer.observed() {
            return false;
        }
        let Some(target) = self.proved_target() else {
            return false;
        };
        let Some(snapshot) = &self.lookup_state else {
            return false;
        };
        if snapshot.state.baseline.source_point_entry.is_some()
            || snapshot.state.baseline.logical_source_input.is_some()
        {
            return false;
        }
        if snapshot
            .state
            .source_execution_observed(target.identity.as_ref())
            || snapshot.state.source_step_observed()
            || snapshot.state.unmodelled_reentry()
        {
            return false;
        }
        let Some(entry) = &snapshot.state.baseline.native_entry else {
            // This is the explicit fresh authoring entry contract already used
            // by command lookup, revoked by observed or opaque callbacks.
            return !snapshot.state.opaque_domain && target.registry_backed;
        };
        let Some(runtime) = target
            .identity
            .as_ref()
            .and_then(|identity| identity.runtime)
        else {
            return false;
        };
        if runtime.interpreter != entry.interpreter {
            return false;
        }
        let rows = entry
            .commands
            .iter()
            .filter(|row| row.token == runtime.token)
            .collect::<Vec<_>>();
        !rows.is_empty() && rows.iter().all(|row| !row.has_execution_trace)
    }

    /// The same observer owner for a caller's complete original invocation.
    /// Source instance, current frame and full lookup/execution implementation
    /// must agree before reborrowing the actual Native entry token ledger.
    pub(crate) fn original_unobserved_native_dispatch_for_tokens(
        &self,
        tokens: &crate::command_binding::ir::CommandTokens,
        target: &super::SourceCommandTarget,
    ) -> bool {
        if tokens.source_binding() != Some(self)
            || self.original_lexer_config_for_tokens(tokens).is_none()
        {
            return false;
        }
        let Some(head) = self.original_head_name_input(tokens) else {
            return false;
        };
        let Some(snapshot) = self.lookup_state.as_ref() else {
            return false;
        };
        let Some(site) = self.invocation_site() else {
            return false;
        };
        snapshot.state.current_source_origin.as_ref() == Some(&site.source)
            && snapshot.state.variable_frame == self.variable_frame
            && head.is_current(&self.variable_context)
            && target
                .identity
                .as_ref()
                .and_then(|identity| identity.runtime)
                .is_some()
            && self.proved_execution_target() == Some(target)
            && self.proved_target() == Some(target)
            && self.unobserved_native_dispatch()
    }

    /// Source-semantic absence for a separately sealed future fresh allocation.
    /// This does not borrow or manufacture a physical Native token ledger row.
    pub(crate) fn original_fresh_procedure_unobserved_for_tokens(
        &self,
        tokens: &crate::command_binding::ir::CommandTokens,
        target: &super::SourceCommandTarget,
    ) -> bool {
        if tokens.source_binding() != Some(self)
            || self.original_lexer_config_for_tokens(tokens).is_none()
            || self.entered_execution_observer.observed()
            || self.proved_execution_target() != Some(target)
            || self.proved_target() != Some(target)
            || self.direct_procedure_target(&target.command) != Some(target)
        {
            return false;
        }
        let Some(head) = self.original_head_name_input(tokens) else {
            return false;
        };
        let Some(snapshot) = self.lookup_state.as_ref() else {
            return false;
        };
        let Some(site) = self.invocation_site() else {
            return false;
        };
        let Some(allocation) = target.implementation_allocation.as_ref() else {
            return false;
        };
        snapshot.state.current_source_origin.as_ref() == Some(&site.source)
            && snapshot.state.variable_frame == self.variable_frame
            && head.is_current(&self.variable_context)
            && snapshot
                .state
                .command_observers
                .fresh_procedures
                .get(allocation)
                .is_some_and(|receipt| receipt.admits(&snapshot.state, target))
    }

    /// Whether this point belongs to original authored document bytes.
    #[must_use]
    pub fn is_authored_source(&self) -> bool {
        self.source_origin().is_some_and(|origin| {
            matches!(
                origin.kind(),
                tcl_names::origin::SourceOriginKind::Authored(_)
            )
        })
    }
}

impl SourceCommandBindings {
    /// Possible dispatches recorded inside bodies entered from this exact
    /// invocation. Each binding retains its original source and activation.
    /// Alternative entered observations remain possible calls. Deferred
    /// declarations lack an entered owner and are excluded; this inventory
    /// proves neither unconditional entry nor the parent's effects.
    #[must_use]
    pub(crate) fn possible_entered_body_invocations(
        &self,
        invocation: &CommandAllocationSite,
    ) -> Vec<SourceInvocationBinding> {
        let mut pending = vec![invocation.clone()];
        let mut visited = std::collections::BTreeSet::new();
        let mut dispatches = std::collections::BTreeSet::new();
        while let Some(parent) = pending.pop() {
            if !visited.insert(parent.clone()) {
                continue;
            }
            let Some(arguments) = self.entered_scripts.get(&parent) else {
                continue;
            };
            for observation in arguments.values().flatten() {
                let Some(frame) = &observation.frame else {
                    continue;
                };
                let script = &observation.source;
                let points = if self.root_origin.as_ref() == Some(&script.origin) {
                    self.points.as_slice()
                } else {
                    self.origin_points
                        .get(&script.origin)
                        .map_or(&[][..], Vec::as_slice)
                };
                for point in points.iter().filter(|point| {
                    point.dispatch
                        && &point.state.variable_frame == frame
                        && point.offset >= script.base()
                        && u64::from(point.offset)
                            < u64::from(script.base()) + script.text.len() as u64
                        && !self.deferred.values().any(|body| {
                            body.source_origin.as_ref() == Some(&script.origin)
                                && body.offset >= script.base()
                                && body.offset <= point.offset
                                && u64::from(point.offset)
                                    < u64::from(body.offset) + body.source.len() as u64
                        })
                }) {
                    let site = CommandAllocationSite {
                        source: Arc::clone(&script.origin),
                        offset: point.offset,
                    };
                    if dispatches.insert(site.clone()) {
                        pending.push(site);
                    }
                }
            }
        }
        dispatches
            .into_iter()
            .map(|site| self.invocation_at_origin(&site.source, site.offset))
            .collect()
    }

    /// Source instance selected by this proof inventory.
    #[must_use]
    pub fn source_origin(&self) -> Option<&Arc<SourceOriginId>> {
        self.root_origin.as_ref()
    }

    /// Resolve an implicit reached math call after all of its operands evaluated.
    /// The exact origin and AST start distinguish derived scripts and repeated calls.
    /// Missing inventory is explicit uncertainty, never a nominal built-in lookup.
    #[must_use]
    pub fn implicit_math_invocation_at(
        &self,
        origin: &Arc<SourceOriginId>,
        site: u32,
        function: &str,
    ) -> SourceInvocationBinding {
        let Some(bindings) =
            self.implicit_math_invocations
                .get(&(Arc::clone(origin), site, function.to_owned()))
        else {
            return SourceInvocationBinding::default();
        };
        let has_actual = bindings.iter().any(|binding| {
            binding.runtime_reachability != super::SourceRuntimeReachability::Conditional
        });
        let mut bindings = bindings.iter().filter(|binding| {
            !has_actual
                || binding.runtime_reachability != super::SourceRuntimeReachability::Conditional
        });
        let Some(first) = bindings.next() else {
            return SourceInvocationBinding::default();
        };
        let mut result = first.clone();
        for binding in bindings {
            result.join(binding);
        }
        result
    }

    /// Retain recorded original function occurrences in this source range.
    /// Actual observations and checked preview topology keep distinct purposes.
    #[must_use]
    pub fn implicit_math_invocations_for_script(
        &self,
        script: &ExecutedScriptSource,
    ) -> Vec<super::SourceMathInvocation> {
        let mut calls = Vec::new();
        for ((origin, site, function), _) in
            math_sites_within(&self.implicit_math_invocations, script)
        {
            if original_math_site_within(script, origin, *site)
                && self
                    .implicit_math_invocation_at(origin, *site, function)
                    .runtime_reachability
                    != super::SourceRuntimeReachability::Conditional
            {
                calls.push(super::SourceMathInvocation::from_reached(
                    super::SourceImplicitMathInvocation {
                        origin: Arc::clone(origin),
                        site: *site,
                        function: function.clone(),
                        unobserved: self
                            .implicit_math_invocation_at(origin, *site, function)
                            .unobserved_native_dispatch(),
                        object_callback_effects: self
                            .object_callback_effects
                            .get(&tcl_names::command::CommandAllocationSite {
                                source: Arc::clone(origin),
                                offset: *site,
                            })
                            .copied(),
                        command_binding: Some(
                            self.implicit_math_invocation_at(origin, *site, function),
                        ),
                        fixed_functions: None,
                        fixed_prerequisite: None,
                    },
                ));
            }
        }
        for ((origin, site, function), observations) in
            math_sites_within(&self.implicit_fixed_math_invocations, script)
        {
            let mut actual = observations
                .iter()
                .filter(|observation| !observation.declaration_preview);
            let Some(first) = actual.next() else {
                continue;
            };
            if !actual.all(|observation| observation == first) {
                continue;
            }
            let table = &first.prerequisite;
            if original_math_site_within(script, origin, *site) {
                calls.push(super::SourceMathInvocation::from_reached(
                    super::SourceImplicitMathInvocation {
                        origin: Arc::clone(origin),
                        site: *site,
                        function: function.clone(),
                        unobserved: table.is_some(),
                        object_callback_effects: self
                            .object_callback_effects
                            .get(&tcl_names::command::CommandAllocationSite {
                                source: Arc::clone(origin),
                                offset: *site,
                            })
                            .copied(),
                        command_binding: None,
                        fixed_functions: table.as_ref().map(|proof| proof.table.clone()),
                        fixed_prerequisite: table.clone(),
                    },
                ));
            }
        }
        self.extend_conditional_math_invocations(script, &mut calls);
        calls
            .sort_by(|left, right| (left.site, &left.function).cmp(&(right.site, &right.function)));
        calls
    }

    fn extend_conditional_math_invocations(
        &self,
        script: &ExecutedScriptSource,
        calls: &mut Vec<super::SourceMathInvocation>,
    ) {
        // Checked topology remains visible when actual function preparation or
        // dispatch is unavailable. It never replaces a reached proof at a site.
        for observations in self.conditional_expression_evaluations.values() {
            let Some(expression) = observations.first() else {
                continue;
            };
            // A call site is at or after its expression's base in the same
            // origin, so an expression elsewhere or past the script adds none.
            if expression.source().origin != script.origin
                || u64::from(expression.source().base())
                    >= u64::from(script.base()) + script.text.len() as u64
            {
                continue;
            }
            // Only a call site inside the script is ever added, so an
            // expression without one is skipped before its rows are compared.
            let function_calls = expression.tree().function_calls();
            if !function_calls.iter().any(|(_, start, _)| {
                expression
                    .source()
                    .base()
                    .checked_add(*start)
                    .is_some_and(|site| {
                        original_math_site_within(script, &expression.source().origin, site)
                    })
            }) {
                continue;
            }
            if !observations.iter().all(|other| other == expression)
                || !matches!(
                    expression.source().mapping,
                    tcl_names::origin::ExecutedScriptMapping::Contiguous { .. }
                )
            {
                continue;
            }
            for (function, start, arity) in function_calls {
                let Some(site) = expression.source().base().checked_add(start) else {
                    continue;
                };
                if original_math_site_within(script, &expression.source().origin, site)
                    && !calls.iter().any(|call| {
                        call.origin == expression.source().origin
                            && call.site == site
                            && call.function == function
                    })
                {
                    calls.push(super::SourceMathInvocation::from_conditional(
                        expression.clone(),
                        function,
                        site,
                        arity,
                    ));
                }
            }
        }
    }

    /// Original checked function topology alongside actual reached proofs.
    /// Conditional occurrences retain an unmet binding-validation obligation.
    #[must_use]
    pub fn math_invocations_for_script(
        &self,
        registry: tcl_registry::facts::FactView<'_>,
        script: &ExecutedScriptSource,
    ) -> Vec<super::SourceMathInvocation> {
        #[cfg(any(test, debug_assertions))]
        let _timing = super::root_owner_work::Timing::at(super::root_owner_work::Query::BodyMath);
        let mut calls = self.implicit_math_invocations_for_script(script);
        let Some(config) = self.lexer_config else {
            return calls;
        };
        let start = script.base() as usize;
        if !matches!(
            script.mapping,
            tcl_names::origin::ExecutedScriptMapping::Contiguous { .. }
        ) || script
            .origin
            .source_image()
            .bytes()
            .get(start..start + script.text.len())
            != Some(script.text.bytes())
        {
            return calls;
        }
        let Some(segments) = tcl_source::segment::segment_commands_image_with_offset_and_config(
            &script.text,
            0,
            config.nested(),
        ) else {
            return calls;
        };
        let surface = tcl_registry::model::DocumentCommandSurface::new(registry, None);
        for segment in segments {
            let mut tokens = crate::command_binding::ir::CommandTokens::from_segmented(
                &script.text.source_map(),
                config,
                &segment,
            );
            tcl_ir::rebase::rebase_command_tokens(&mut tokens, i64::from(script.base()));
            self.stamp_original_tokens(&mut tokens);
            let mut originals = vec![tokens.clone()];
            originals.extend(
                crate::word_subst::original_lifted_calls_with_surface(&tokens, config, &surface)
                    .into_iter()
                    .filter_map(|call| call.tokens),
            );
            for tokens in originals {
                let Some(expression) = tokens.source_binding().and_then(|binding| {
                    binding.conditional_expression_evaluation(registry, &tokens)
                }) else {
                    continue;
                };
                for (function, offset, arity) in expression.tree().function_calls() {
                    let Some(site) = expression.source().base().checked_add(offset) else {
                        continue;
                    };
                    if !calls.iter().any(|call| {
                        call.origin == expression.source().origin
                            && call.site == site
                            && call.function == function
                    }) {
                        calls.push(super::SourceMathInvocation::from_conditional(
                            expression.clone(),
                            function,
                            site,
                            arity,
                        ));
                    }
                }
            }
        }
        calls
            .sort_by(|left, right| (left.site, &left.function).cmp(&(right.site, &right.function)));
        calls
    }

    /// Select retained proofs in this evaluated body's actual source instance.
    /// No source interpretation or fresh entry assumption is performed.
    #[must_use]
    pub fn selected_source(&self, script: &ExecutedScriptSource) -> Option<Self> {
        let mut selected = self.clone();
        if self.root_origin.as_ref() != Some(&script.origin) {
            selected.points = self
                .origin_points
                .get(&script.origin)
                .cloned()
                .unwrap_or_default()
                .into();
            selected.variable_accesses = self
                .origin_variable_accesses
                .get(&script.origin)
                .cloned()
                .unwrap_or_default()
                .into();
            selected.root_origin = Some(Arc::clone(&script.origin));
            selected.dispatch_points.clear();
            for (index, point) in selected.points.iter().enumerate() {
                if point.dispatch {
                    selected
                        .dispatch_points
                        .entry(point.offset)
                        .or_default()
                        .push(index);
                }
            }
        }
        Some(selected)
    }

    /// Select retained body observations in one exact namespace incarnation.
    /// This filters existing source receipts and constructs no entry, body
    /// reachability, variable read, or native compilation evidence.
    #[must_use]
    pub fn selected_source_in_context(
        &self,
        script: &ExecutedScriptSource,
        namespace: &tcl_names::namespace::SourceNamespaceKey,
    ) -> Option<Self> {
        let mut selected = self.selected_source(script)?;
        selected.retain_pre_handler_failure_namespace(&script.origin, namespace);
        let points_changed = selected
            .points
            .iter()
            .any(|point| &point.namespace_key != namespace);
        if points_changed {
            selected
                .points
                .retain(|point| &point.namespace_key == namespace);
            selected.dispatch_points.clear();
            for (index, point) in selected.points.iter().enumerate() {
                if point.dispatch {
                    selected
                        .dispatch_points
                        .entry(point.offset)
                        .or_default()
                        .push(index);
                }
            }
        }
        selected.phases.update_if_needed(
            |phases| {
                phases
                    .iter()
                    .any(|phase| &phase.point.namespace_key != namespace)
            },
            |phases| phases.retain(|phase| &phase.point.namespace_key == namespace),
        );
        selected.compiler_invocations.update_if_needed(
            |invocations| {
                invocations.iter().any(|(site, visits)| {
                    site.source == script.origin
                        && visits.iter().any(|visit| &visit.namespace_key != namespace)
                })
            },
            |invocations| {
                for (site, visits) in invocations {
                    if site.source == script.origin {
                        visits.retain(|visit| &visit.namespace_key == namespace);
                    }
                }
            },
        );
        selected.implicit_math_invocations.update_if_needed(
            |invocations| {
                invocations.iter().any(|((origin, _, _), visits)| {
                    visits.is_empty()
                        || origin == &script.origin
                            && visits
                                .iter()
                                .any(|visit| &visit.lookup_namespace_key != namespace)
                })
            },
            |invocations| {
                for ((origin, _, _), visits) in invocations.iter_mut() {
                    if origin == &script.origin {
                        visits.retain(|visit| &visit.lookup_namespace_key == namespace);
                    }
                }
                invocations.retain(|_, visits| !visits.is_empty());
            },
        );
        selected.expression_preparations.update_if_needed(
            |preparations| {
                preparations.iter().any(|(site, proofs)| {
                    site.source == script.origin
                        && proofs.as_ref().is_some_and(|proofs| {
                            proofs.iter().any(|proof| &proof.namespace_key != namespace)
                        })
                })
            },
            |preparations| {
                for (site, proofs) in preparations {
                    if site.source == script.origin
                        && let Some(proofs) = proofs
                    {
                        proofs.retain(|proof| &proof.namespace_key == namespace);
                    }
                }
            },
        );
        // Selecting nonempty read alternatives still uses the original joined
        // context owner; namespace membership cannot recreate discarded proof.
        if !selected.variable_accesses.is_empty() {
            for accesses in selected.variable_accesses.values_mut() {
                *accesses = accesses
                    .iter()
                    .filter_map(|access| access.selected_namespace_context(namespace))
                    .collect();
            }
        }
        Some(selected)
    }

    /// Query dispatch in an exact evaluated source instance rather than an
    /// authored offset that may coincide with unrelated materialised text.
    #[must_use]
    pub fn invocation_at_origin(
        &self,
        origin: &Arc<SourceOriginId>,
        offset: u32,
    ) -> SourceInvocationBinding {
        if self.root_origin.as_ref() == Some(origin) {
            self.invocation_at_source("", offset)
        } else {
            self.attach_invocation_reads(
                Self::query_dispatch_points(
                    self.origin_points
                        .get(origin)
                        .into_iter()
                        .flatten()
                        .filter(|point| point.dispatch && point.offset == offset),
                ),
                Some(origin),
                offset,
            )
        }
    }

    /// Exact script selected by every recorded entry for an effective operand.
    /// Different evaluated values or source mappings withdraw this projection.
    #[must_use]
    pub fn executed_script_at(
        &self,
        invocation: &CommandAllocationSite,
        argument: usize,
    ) -> Option<&ExecutedScriptSource> {
        let scripts = self.entered_scripts.get(invocation)?.get(&argument)?;
        let first = &scripts.first()?.source;
        scripts
            .iter()
            .all(|observation| &observation.source == first)
            .then_some(first)
    }

    /// Exact namespace incarnation of the unanimous actual entered frame.
    /// This selects retained observations and supplies no body-entry authority.
    #[must_use]
    pub(crate) fn executed_script_entry_namespace_context_at(
        &self,
        invocation: &CommandAllocationSite,
        argument: usize,
        source: &ExecutedScriptSource,
    ) -> Option<&tcl_names::namespace::SourceNamespaceKey> {
        let observations = self.entered_scripts.get(invocation)?.get(&argument)?;
        let first = observations.first()?;
        let frame = first.frame.as_ref()?;
        if &first.source != source
            || !observations.iter().all(|observation| {
                &observation.source == source && observation.frame.as_ref() == Some(frame)
            })
        {
            return None;
        }
        let namespace = first.namespace.as_ref()?;
        observations
            .iter()
            .all(|observation| observation.namespace.as_ref() == Some(namespace))
            .then_some(namespace)
    }

    /// Retained actual entry context, or an explicitly authored frame when no
    /// native entry exists. Native presentations never cross this boundary.
    pub(crate) fn executed_script_entry_namespace_key_at(
        &self,
        invocation: &CommandAllocationSite,
        argument: usize,
        source: &ExecutedScriptSource,
    ) -> Option<tcl_names::namespace::SourceNamespaceKey> {
        self.executed_script_entry_namespace_context_at(invocation, argument, source)
            .cloned()
    }

    /// Unanimous retained context for an original body, independently of a
    /// particular call site. Unknown frames and distinct incarnations prevent
    /// selection; a displayed namespace never supplies the missing identity.
    pub(crate) fn executed_script_namespace_context(
        &self,
        source: &ExecutedScriptSource,
    ) -> Option<tcl_names::namespace::SourceNamespaceKey> {
        use tcl_names::variable::VariableExecutionFrame;
        let frame_key = |frame: &tcl_names::variable::VariableExecutionFrame| {
            if let Some(key) = frame.namespace_identity() {
                return Some(key.clone());
            }
            if self.final_state.baseline.native_entry.is_some() {
                return None;
            }
            match frame.layout() {
                VariableExecutionFrame::Global => {
                    Some(tcl_names::namespace::SourceNamespaceKey::authored("::"))
                }
                VariableExecutionFrame::Namespace(namespace)
                | VariableExecutionFrame::NamespaceActivation { namespace, .. }
                | VariableExecutionFrame::Procedure { namespace, .. } => Some(
                    tcl_names::namespace::SourceNamespaceKey::authored(namespace),
                ),
                VariableExecutionFrame::Selected { namespace, .. } => namespace
                    .as_ref()
                    .map(tcl_names::namespace::SourceNamespaceKey::authored),
                _ => None,
            }
        };
        let mut entered = self.entered_scripts.values().flat_map(|arguments| {
            arguments.values().flatten().filter_map(|observation| {
                if &observation.source != source {
                    return None;
                }
                // None retains source selection for a declaration or a call
                // that did not enter. It supplies no actual frame alternative.
                observation
                    .frame
                    .as_ref()
                    .map(|_| observation.namespace.clone())
            })
        });
        if let Some(first) = entered.next() {
            let first = first?;
            return entered
                .all(|key| key.as_ref() == Some(&first))
                .then_some(first);
        }
        let mut conditional = self.entered_scripts.values().flat_map(|arguments| {
            arguments
                .values()
                .flatten()
                .filter(|observation| &observation.source == source && observation.frame.is_none())
                .map(|observation| observation.conditional_namespace.clone())
        });
        if let Some(first) = conditional.next().flatten() {
            let mut declared = self.deferred.values().filter(|body| {
                body.executed_script
                    .as_ref()
                    .is_some_and(|(_, _, retained)| retained == source)
            });
            if declared.next().is_none() && conditional.all(|key| key.as_ref() == Some(&first)) {
                return Some(first);
            }
        }
        let mut declared = self.deferred.values().filter_map(|body| {
            let (_, _, retained) = body.executed_script.as_ref()?;
            (retained == source).then(|| {
                if body.receiver_method {
                    frame_key(body.future_frame.as_ref()?)
                } else {
                    Some(body.namespace_key.clone())
                }
            })
        });
        let first = declared.next()??;
        declared
            .all(|context| context.as_ref() == Some(&first))
            .then_some(first)
    }

    /// Exact evaluated body entered from one original word in this source root.
    #[must_use]
    pub fn executed_script_for_word(&self, span: tcl_lexer::Span) -> Option<&ExecutedScriptSource> {
        self.executed_script_for_element(span, None)
    }

    /// Exact evaluated body entered from a selected native list element.
    #[must_use]
    pub fn executed_script_for_list_element(
        &self,
        span: tcl_lexer::Span,
        element: usize,
    ) -> Option<&ExecutedScriptSource> {
        self.executed_script_for_element(span, Some(element))
    }

    fn executed_script_for_element(
        &self,
        span: tcl_lexer::Span,
        element: Option<usize>,
    ) -> Option<&ExecutedScriptSource> {
        let scripts = self.entered_words.get(&(
            Arc::clone(self.root_origin.as_ref()?),
            (span.start(), span.end()),
            element,
        ))?;
        let first = scripts.first()?;
        scripts
            .iter()
            .all(|script| script == first)
            .then_some(first)
    }

    /// Diagnose a selected materialised body's own missing slots at the
    /// actual written body word. Its inner offsets have no document geometry.
    pub(crate) fn materialised_command_absences(&self) -> Vec<(tcl_lexer::Span, String, String)> {
        let Some(root) = &self.root_origin else {
            return Vec::new();
        };
        let mut missing = Vec::new();
        for (origin, (start, end), element) in self.entered_words.keys() {
            if origin != root || element.is_some() {
                continue;
            }
            let span = tcl_lexer::Span::new(*start, *end);
            let Some(script) = self.executed_script_for_word(span) else {
                continue;
            };
            let tcl_names::origin::SourceOriginKind::Derived {
                parent,
                arguments,
                kind: tcl_names::origin::MaterialisedSourceKind::Script,
                ..
            } = script.origin.kind()
            else {
                continue;
            };
            let [argument] = arguments.as_slice() else {
                continue;
            };
            if &parent.source != root || parent.offset >= span.start() {
                continue;
            }
            let binding = self.invocation_at_origin(root, parent.offset);
            let native_c = binding.lookup_state.as_ref().is_some_and(|snapshot| {
                matches!(
                    snapshot
                        .state
                        .baseline
                        .dialect
                        .and_then(tcl_native_model::InvocationDialect::native_string_protocol),
                    Some(tcl_syntax::native_string::NativeStringProtocol::C(_))
                )
            });
            if !native_c
                || binding.runtime_reachability() != super::SourceRuntimeReachability::Reached
                || binding
                    .proved_execution_target()
                    .is_none_or(|target| !target.prepended.is_empty())
                || binding
                    .evaluated_argument_words
                    .get(*argument)
                    .and_then(crate::registry_invocation::EffectiveInvocationWord::literal_bytes)
                    != Some(script.text.bytes())
            {
                continue;
            }
            let mut dispatch = std::collections::BTreeMap::<_, Vec<_>>::new();
            for point in self.origin_points.get(&script.origin).into_iter().flatten() {
                if point.dispatch {
                    dispatch.entry(point.offset).or_default().push(point);
                }
            }
            for points in dispatch.into_values() {
                let binding = Self::query_dispatch_points(points.into_iter());
                if binding.runtime_reachability() != super::SourceRuntimeReachability::Reached
                    || binding.selected_slot_diagnostic_presence().knowledge
                        != tcl_core_types::Knowledge::Absent
                {
                    continue;
                }
                let Some(head) = binding.original_recorded_head_name_input() else {
                    continue;
                };
                if let (Ok(name), Some(namespace)) = (
                    std::str::from_utf8(head.bytes()),
                    binding.lookup_namespace_key.display(),
                ) {
                    missing.push((span, name.to_owned(), namespace));
                }
            }
        }
        missing.sort_unstable_by(|(a, name_a, ns_a), (b, name_b, ns_b)| {
            (a.start(), a.end(), name_a, ns_a).cmp(&(b.start(), b.end(), name_b, ns_b))
        });
        missing.dedup();
        missing
    }

    pub(super) fn restored_script_source(
        &self,
        script: &super::Script,
    ) -> Option<ExecutedScriptSource> {
        let original = script.executed_source.as_ref()?;
        let anchor = script
            .statements
            .first()
            .map(|statement| statement.span().start())
            .or_else(|| {
                script
                    .command_binding_sites
                    .iter()
                    .next()
                    .map(|site| site.span.start())
            });
        let root = self.root_origin.as_ref()?;
        let mut matching = self
            .entered_words
            .values()
            .flatten()
            .chain(
                self.entered_scripts
                    .values()
                    .flat_map(|arguments| arguments.values().flatten())
                    .map(|observation| &observation.source),
            )
            .chain(self.compilation_sources.values().filter_map(Option::as_ref))
            .filter(|source| {
                source.origin == *root
                    && source.text == original.text
                    && anchor.is_none_or(|anchor| {
                        anchor >= source.base()
                            && usize::try_from(anchor - source.base())
                                .is_ok_and(|relative| relative < source.text.len())
                    })
            });
        if let Some(first) = matching.next() {
            return matching
                .all(|source| source == first)
                .then(|| first.clone());
        }
        // A complete source-root script also has an exact retained carrier,
        // even when Direct entry does not create a compiler boundary record.
        match root.kind() {
            tcl_names::origin::SourceOriginKind::Authored(text)
            | tcl_names::origin::SourceOriginKind::Loaded { source: text, .. }
            | tcl_names::origin::SourceOriginKind::Derived { source: text, .. }
                if text.bytes() == original.text.bytes() =>
            {
                ExecutedScriptSource::contiguous_image(Arc::clone(root), original.text.clone(), 0)
            }
            _ => None,
        }
    }

    pub(super) fn record_executed_word(
        &mut self,
        origin: &Arc<SourceOriginId>,
        span: tcl_lexer::Span,
        element: Option<usize>,
        script: ExecutedScriptSource,
    ) {
        let scripts = self
            .entered_words
            .entry((Arc::clone(origin), (span.start(), span.end()), element))
            .or_default();
        if !scripts.contains(&script) {
            scripts.push(script);
        }
    }

    pub(super) fn record_executed_script(
        &mut self,
        invocation: CommandAllocationSite,
        argument: usize,
        script: ExecutedScriptSource,
        frame: Option<&tcl_names::variable::VariableExecutionFrame>,
        namespace: Option<&tcl_names::namespace::SourceNamespaceKey>,
    ) {
        let scripts = self
            .entered_scripts
            .entry(invocation)
            .or_default()
            .entry(argument)
            .or_default();
        let observation = EnteredScriptObservation {
            source: script,
            frame: frame.cloned(),
            namespace: frame.and(namespace).cloned(),
            receiver_context: None,
            conditional_namespace: None,
        };
        if !scripts.contains(&observation) {
            scripts.push(observation);
        }
    }

    /// A body operand that runs in the invoking command's own frame under a
    /// conditional entry retains that frame's namespace, never an entry.
    pub(super) fn record_conditional_in_frame_script(
        &mut self,
        invocation: CommandAllocationSite,
        argument: usize,
        script: ExecutedScriptSource,
        namespace: Option<&tcl_names::namespace::SourceNamespaceKey>,
    ) {
        let scripts = self
            .entered_scripts
            .entry(invocation)
            .or_default()
            .entry(argument)
            .or_default();
        let observation = EnteredScriptObservation {
            source: script,
            frame: None,
            namespace: None,
            receiver_context: None,
            conditional_namespace: namespace.cloned(),
        };
        if !scripts.contains(&observation) {
            scripts.push(observation);
        }
    }

    pub(super) fn record_original_receiver_body_context(
        &mut self,
        invocation: &CommandAllocationSite,
        argument: usize,
        source: &ExecutedScriptSource,
        frame: &tcl_names::variable::VariableExecutionFrame,
        context: Option<Arc<super::original_receiver_body_context::OriginalReceiverBodyContext>>,
    ) {
        let Some(context) = context else {
            return;
        };
        let Some(observations) = self
            .entered_scripts
            .get_mut(invocation)
            .and_then(|arguments| arguments.get_mut(&argument))
        else {
            return;
        };
        let Some(index) = observations.iter().position(|observation| {
            &observation.source == source
                && observation.frame.as_ref() == Some(frame)
                && observation.receiver_context.is_none()
        }) else {
            if observations
                .iter()
                .any(|observation| observation.receiver_context.as_ref() == Some(&context))
            {
                return;
            }
            if let Some(previous) = observations.iter().find(|observation| {
                &observation.source == source && observation.frame.as_ref() == Some(frame)
            }) {
                let mut alternative = previous.clone();
                alternative.receiver_context = Some(context);
                observations.push(alternative);
            }
            return;
        };
        observations[index].receiver_context = Some(context);
    }

    /// Only unanimous actual entered receiver observations supply an entry
    /// snapshot. A lexical method body supplies no declaring provider.
    pub(crate) fn original_receiver_body_context(
        &self,
        source: &ExecutedScriptSource,
    ) -> Option<Arc<super::original_receiver_body_context::OriginalReceiverBodyContext>> {
        let mut observations = self
            .entered_scripts
            .values()
            .flat_map(|arguments| arguments.values().flatten())
            .filter(|observation| &observation.source == source && observation.frame.is_some());
        let first = observations.next()?.receiver_context.as_ref()?;
        observations
            .all(|observation| observation.receiver_context.as_ref() == Some(first))
            .then(|| Arc::clone(first))
    }

    /// Exact declaration `ParamList`, independent of method entry or provider.
    pub(crate) fn original_script_formals(
        &self,
        source: &ExecutedScriptSource,
    ) -> Option<Arc<super::formal_topology::OriginalFormalTopology>> {
        let mut matching = self.deferred.values().filter(|body| {
            body.executed_script
                .as_ref()
                .is_some_and(|(_, _, retained)| retained == source)
        });
        let first = matching.next()?.original_parameters.as_ref()?;
        matching
            .all(|body| body.original_parameters.as_ref() == Some(first))
            .then(|| Arc::new(first.clone()))
    }

    pub(super) fn record_origin_point(&mut self, point: SourceBindingPoint) {
        let Some(origin) = &point.state.current_source_origin else {
            return;
        };
        let points = self.origin_points.entry(Arc::clone(origin)).or_default();
        if let Some(previous) = points.iter_mut().find(|previous| {
            previous.dispatch == point.dispatch
                && previous.declaration_preview == point.declaration_preview
                && previous.offset == point.offset
                && previous.namespace == point.namespace
                && previous.realm == point.realm
                && previous.state.variable_frame == point.state.variable_frame
        }) {
            if previous.head != point.head {
                previous.head = None;
            }
            previous
                .method_prefix_arguments
                .retain(|prefix| point.method_prefix_arguments.contains(prefix));
            super::join_evaluated_words(
                &mut previous.evaluated_argument_values,
                &point.evaluated_argument_values,
            );
            previous.state.join(&point.state);
            previous.compiled_execution.join(&point.compiled_execution);
            super::compiled_invocation::join_argument_words(
                &mut previous.evaluated_argument_words,
                &point.evaluated_argument_words,
            );
            previous.invalidate_derived();
        } else {
            points.push(point);
        }
    }
}

/// The rows whose site lies within `script`, in inventory order. Rows order
/// by origin and then site, so they are one contiguous run.
fn math_sites_within<'a, V>(
    rows: &'a std::collections::BTreeMap<super::ImplicitMathSite, V>,
    script: &'a ExecutedScriptSource,
) -> impl Iterator<Item = (&'a super::ImplicitMathSite, &'a V)> {
    rows.range((Arc::clone(&script.origin), script.base(), String::new())..)
        .take_while(move |((origin, site, _), _)| original_math_site_within(script, origin, *site))
}

fn original_math_site_within(
    script: &ExecutedScriptSource,
    origin: &Arc<SourceOriginId>,
    site: u32,
) -> bool {
    origin == &script.origin
        && site >= script.base()
        && u64::from(site) < u64::from(script.base()) + script.text.len() as u64
}

impl super::ModuleCommandBindings {
    /// The entry purpose retained in this source state. Callers must first join
    /// their original source/argument/declaration geometry to this same state;
    /// this projection supplies no invocation, layout, frame or execution grant.
    pub(crate) fn retained_original_source_purpose(
        &self,
        metadata: crate::registry_invocation::InvocationMetadataContext<'_>,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<OriginalInvocationSourcePurpose> {
        if !metadata.matches_registry(registry)
            || self.baseline.registry_snapshot.as_ref() != Some(&registry.snapshot().semantic_key())
        {
            return None;
        }
        let original = &self.baseline.metadata_context;
        match (
            original.source_analysis_input(),
            metadata.source_analysis_input(),
        ) {
            (Some(original), Some(input))
                if original == input || original == &input.for_nested_source() => {}
            (None, None) if original.is_standalone() && metadata.is_standalone() => {}
            _ => return None,
        }
        if self.baseline.source_point_entry.is_some() {
            // Inherited naming state supplies no implicit invocation purpose.
            return None;
        }
        if self.baseline.native_entry.is_some() {
            return Some(OriginalInvocationSourcePurpose::Execution);
        }
        if self.baseline.unknown_entry {
            return None;
        }
        if let Some(input) = metadata.source_analysis_input() {
            if self.baseline.logical_source_input.is_some() {
                let logical = self.logical_source_name_advice_input()?;
                return (logical == input || logical == &input.for_nested_source())
                    .then_some(OriginalInvocationSourcePurpose::Logical);
            }
            return OriginalInvocationSourcePurpose::from_authored_simulation_policy(
                self.baseline.execution_name_policy,
            );
        }
        original
            .is_standalone()
            .then_some(OriginalInvocationSourcePurpose::Standalone)
    }
}

/// The source purpose binding proved for a module's invocations.
pub trait ModuleInvocationSource {
    /// Purpose of this module's retained entry for an implicit operation lacking
    /// an actual invocation receiver. Availability and raw Logical eligibility
    /// cannot select its purpose; Native entries still need a separate token
    /// owner before any trace absence is usable.
    #[doc(hidden)]
    #[must_use]
    fn original_invocation_source_purpose(
        &self,
        registry: tcl_registry::facts::FactView<'_>,
        metadata: crate::registry_invocation::InvocationMetadataContext<'_>,
    ) -> Option<OriginalInvocationSourcePurpose>;
}

impl ModuleInvocationSource for crate::command_binding::ir::Module {
    #[doc(hidden)]
    fn original_invocation_source_purpose(
        &self,
        registry: tcl_registry::facts::FactView<'_>,
        metadata: crate::registry_invocation::InvocationMetadataContext<'_>,
    ) -> Option<OriginalInvocationSourcePurpose> {
        let original =
            crate::registry_invocation::InvocationMetadataContext::for_module(registry, self)?;
        if !metadata.matches_registry(registry)
            || original.source_analysis_input() != metadata.source_analysis_input()
            || original.is_standalone() != metadata.is_standalone()
        {
            return None;
        }
        if self.source_entry().source_point_entry.is_some() {
            return None;
        }
        if self.source_entry().native_entry.is_some() {
            return Some(OriginalInvocationSourcePurpose::Execution);
        }
        if self.source_entry().unknown_entry {
            return None;
        }
        let options = self.source_entry().options();
        if let Some(input) = metadata.source_analysis_input() {
            if self.source_entry().logical_source_input.is_some() {
                let logical =
                    options.retained_logical_source_input(registry, Some(self.lexer_config))?;
                return (logical == *input || logical.for_nested_source() == *input)
                    .then_some(OriginalInvocationSourcePurpose::Logical);
            }
            let retained_input = self
                .source_entry()
                .metadata_context
                .source_analysis_input()?;
            if retained_input != input && retained_input != &input.for_nested_source() {
                return None;
            }
            return OriginalInvocationSourcePurpose::from_authored_simulation_policy(
                self.source_entry().execution_name_policy,
            );
        }
        (metadata.is_standalone() && options.retained_metadata_context().is_standalone())
            .then_some(OriginalInvocationSourcePurpose::Standalone)
    }
}
