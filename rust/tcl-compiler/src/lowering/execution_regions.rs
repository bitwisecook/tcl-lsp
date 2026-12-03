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

//! Proof-gated attachment of registry-owned caller-frame execution contracts.

use super::Lowerer;
use crate::command_binding::ExecutedScriptWords;
use crate::command_binding::ir::CommandTokens;
use crate::command_binding::ir::Script;
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::execution_region::{EvaluatedBodyRegion, ExecutionRegionDependency, RegionSelection};
use crate::registry_invocation::effective_command_words;
use tcl_registry::InvocationArguments;
use tcl_registry::body_execution::{BodyExecutionSelection, BodyExecutionSpec, BodyOperand};
use tcl_source::segment::SegmentedCommand;
use tcl_source::words::SourceSite;
use tcl_syntax::word_rules::WordValueRules;

/// A loader for `package` when the registry declares its commands, through a
/// loaded `SpecTcl` pack or a shipped package spec. The written package key
/// selects matching registry descriptors and their declared aliases. The
/// loader installs the declared surface under the exact written package key.
#[must_use]
pub fn declared_surface_package_loader(
    registry: tcl_registry::facts::FactView<'_>,
    package: &str,
    policy: tcl_syntax::naming::NamePolicyProtocol,
) -> Option<crate::command_binding::TrustedPackageLoader> {
    use tcl_registry::native_package::{NativePackageNameKey, matches_package_descriptor};
    let requested = NativePackageNameKey::from_native_units(package.as_bytes(), policy);
    let mut command_surface = Vec::new();
    // The export list a later `namespace import` filters by: the commands the
    // registry marks exported, under the namespace each is published in.
    let mut namespace_exports = std::collections::BTreeMap::<String, Vec<String>>::new();
    for key in registry.command_descriptor_keys() {
        let Some(spec) = registry.get(key.label()) else {
            continue;
        };
        if spec
            .required_package
            .is_none_or(|required| !matches_package_descriptor(requested.bytes(), required))
        {
            continue;
        }
        let rooted = key.rooted_binding_label();
        if spec.is_namespace_exported {
            let (namespace, tail) = tcl_syntax::naming::key_holder_and_tail(&rooted);
            namespace_exports
                .entry(namespace.to_owned())
                .or_default()
                .push(tail.to_owned());
        }
        command_surface.push(rooted);
    }
    if command_surface.is_empty() {
        return None;
    }
    command_surface.sort_unstable();
    for exports in namespace_exports.values_mut() {
        exports.sort_unstable();
    }
    Some(crate::command_binding::TrustedPackageLoader {
        required_core_family: None,
        package: package.to_owned(),
        version: None,
        accepts_any_requested_version: true,
        implementation_id: format!("registry-declared:{package}"),
        compiler_hooks: command_surface
            .iter()
            .map(|command| {
                (
                    command.clone(),
                    tcl_runtime_api::native_compilation::NativeCompilerHookPresence::Absent,
                )
            })
            .collect(),
        command_surface,
        definition_dispatchers: std::collections::BTreeSet::new(),
        optional_command_surface: Vec::new(),
        namespace_exports,
        optional_namespace_exports: std::collections::BTreeMap::new(),
        lookup_dependencies: Vec::new(),
        installed_lookup_dependencies: Vec::new(),
        state_dependency_namespaces: Vec::new(),
        modelled_state_variables: Vec::new(),
    })
}

/// Names some audited release has beyond `present`; none once a version is
/// selected, because that version's surface is then exact.
fn unselected_optional<'a>(
    version: Option<&str>,
    possible: impl FnOnce() -> Vec<&'a str>,
    present: &[&'a str],
) -> Vec<String> {
    if version.is_some() {
        return Vec::new();
    }
    possible()
        .into_iter()
        .filter(|name| !present.contains(name))
        .map(str::to_owned)
        .collect()
}

/// Adapt explicitly selected stock distribution data to the shared source
/// kernel. `None` retains the audited intersection without guessing a version.
#[must_use]
pub fn stock_body_provider_loader(
    provider: tcl_registry::body_execution::StockBodyProvider,
    version: Option<&str>,
) -> Option<crate::command_binding::TrustedPackageLoader> {
    let (commands, exports) = if let Some(version) = version {
        let selected = provider
            .versions
            .iter()
            .find(|selected| selected.version == version)?;
        (
            selected.commands.split_whitespace().collect::<Vec<_>>(),
            selected.exports.split_whitespace().collect::<Vec<_>>(),
        )
    } else {
        (provider.common_commands(), provider.common_exports())
    };
    if commands.is_empty() {
        return None;
    }
    let namespace = provider.namespace.to_owned();
    let optional_commands =
        unselected_optional(version, || provider.possible_commands(), &commands);
    let optional_exports = unselected_optional(version, || provider.possible_exports(), &exports);
    let (core_heads, required_heads) = if let Some(version) = version {
        let heads = provider
            .versions
            .iter()
            .find(|selected| selected.version == version)?
            .core_lookups
            .to_vec();
        (heads.clone(), heads)
    } else {
        (
            provider.possible_core_lookups(),
            provider.common_core_lookups(),
        )
    };
    let lookup_dependencies = provider
        .core_lookup_namespaces
        .iter()
        .flat_map(|namespace| {
            core_heads
                .iter()
                .map(|head| crate::command_binding::TrustedCommandLookup {
                    head: (*head).into(),
                    namespace: (*namespace).into(),
                    registry_identity: crate::naming::rooted_member_key("::", head),
                    required: required_heads.contains(head),
                })
        })
        .collect();
    Some(crate::command_binding::TrustedPackageLoader {
        required_core_family: Some(provider.required_core_family),
        package: provider.package.into(),
        version: version.map(str::to_owned),
        accepts_any_requested_version: false,
        implementation_id: provider.implementation_id.into(),
        // The audited stock body provider surface consists of Tcl procedures.
        compiler_hooks: commands
            .iter()
            .map(|command| {
                (
                    (*command).to_owned(),
                    tcl_runtime_api::native_compilation::NativeCompilerHookPresence::Absent,
                )
            })
            .collect(),
        command_surface: commands.into_iter().map(str::to_owned).collect(),
        definition_dispatchers: std::collections::BTreeSet::new(),
        optional_command_surface: optional_commands,
        optional_namespace_exports: [(namespace.clone(), optional_exports)]
            .into_iter()
            .collect(),
        namespace_exports: [(namespace, exports.into_iter().map(str::to_owned).collect())]
            .into_iter()
            .collect(),
        lookup_dependencies,
        installed_lookup_dependencies: Vec::new(),
        state_dependency_namespaces: provider
            .state_dependency_namespaces
            .iter()
            .map(|namespace| (*namespace).to_owned())
            .collect(),
        modelled_state_variables: provider
            .modelled_state_variables
            .iter()
            .map(|variable| (*variable).to_owned())
            .collect(),
    })
}

type BodyText = Option<(
    tcl_names::origin::ExecutedScriptSource,
    Option<tcl_names::namespace::SourceNamespaceKey>,
)>;

struct SelectedLifecycle {
    setup: BodyText,
    body: BodyText,
    cleanup: BodyText,
    dependencies: Vec<ExecutionRegionDependency>,
    repetition: crate::execution_region::RegionRepetition,
}

struct SelectedProvider<'a> {
    contract: tcl_registry::body_execution::CapturedLifecycleSpec,
    loader: &'a crate::command_binding::TrustedPackageLoader,
    commands: Vec<&'static str>,
    argument_offset: usize,
}

fn hooks_are_absent(
    bindings: &crate::command_binding::SourceCommandBindings,
    hooks: &[&str],
    offset: u32,
) -> bool {
    hooks
        .iter()
        .all(|hook| bindings.command_is_absent_at(hook, offset))
}

fn direct_body_operand(
    bindings: &crate::command_binding::SourceCommandBindings,
    tokens: &CommandTokens,
    effective: &crate::registry_invocation::EffectiveCommandWords,
    operand: Option<BodyOperand>,
    argument_offset: usize,
) -> Option<BodyText> {
    let Some(operand) = operand else {
        return Some(None);
    };
    let argument = operand.argument.checked_add(argument_offset)?;
    let written = effective.written_argument(argument)?;
    let word = tokens.words().get(written + 1)?;
    let script = if let Some(element) = operand.list_element {
        bindings.executed_script_for_list_element(word.source().span, element)
    } else {
        bindings.executed_script_for_word(word.source().span)
    }?;
    let namespace = bindings.executed_script_entry_namespace_key_at(
        tokens.source_binding()?.invocation_site()?,
        argument,
        script,
    );
    Some(Some((script.clone(), namespace)))
}

fn lifecycle_site(
    seg: &SegmentedCommand,
    tokens: &CommandTokens,
) -> Option<tcl_names::command::CommandAllocationSite> {
    Some(tcl_names::command::CommandAllocationSite {
        source: tokens.source_binding()?.source_origin()?.clone(),
        offset: seg.span.start(),
    })
}

fn lifecycle_body_operand(
    bindings: &crate::command_binding::SourceCommandBindings,
    site: &tcl_names::command::CommandAllocationSite,
    phase: crate::command_binding::SourceBodyPhase,
    tokens: &CommandTokens,
    effective: &crate::registry_invocation::EffectiveCommandWords,
    operand: Option<BodyOperand>,
    argument_offset: usize,
) -> Option<BodyText> {
    use crate::command_binding::SourceBodyPhaseReachability;
    match bindings.lifecycle_phase_reachability_at(site, phase) {
        SourceBodyPhaseReachability::NotEntered => Some(None),
        SourceBodyPhaseReachability::MayEntered => {
            direct_body_operand(bindings, tokens, effective, operand, argument_offset)
        }
        SourceBodyPhaseReachability::Unknown => None,
    }
}

impl Lowerer<'_> {
    /// Attach only a proved invocation/provider/phase contract. Runtime argv
    /// remains original; unsupported wrapper effects retain opaque dispatch.
    pub(super) fn attach_evaluated_body(
        &mut self,
        seg: &SegmentedCommand,
        namespace: &str,
        tokens: Box<CommandTokens>,
    ) -> Box<CommandTokens> {
        // Every level of nested body lowering passes through here, so the
        // tokens cross it boxed and the region assembly runs in leaf helpers.
        if self.compilation_scope == tcl_runtime_api::SourceCompilationScope::EnteredSource
            && crate::registry_invocation::proved_native_admitted_inline_operation(&tokens)
                .is_none()
        {
            return tokens;
        }
        if let Some(region) = self.prove_dictionary_scope(seg, namespace, &tokens) {
            return with_evaluated_region(tokens, Some(region));
        }
        let Some(selected) = self.prove_captured_lifecycle(seg, &tokens) else {
            let region = self.prove_possible_bodies(seg, namespace, &tokens);
            return with_evaluated_region(tokens, region);
        };
        self.attach_captured_lifecycle(seg, tokens, selected)
    }

    #[inline(never)]
    fn attach_captured_lifecycle(
        &mut self,
        seg: &SegmentedCommand,
        tokens: Box<CommandTokens>,
        selected: SelectedLifecycle,
    ) -> Box<CommandTokens> {
        let lower = |this: &mut Self, source: BodyText| {
            let Some((source, namespace)) = source else {
                return Script::new();
            };
            // Declaration effects belong to phase entry, not module loading.
            let previous = std::mem::replace(&mut this.suppress_proc_register, true);
            let script = this.lower_original_body(source, namespace.as_ref());
            this.suppress_proc_register = previous;
            script
        };
        let setup = lower(self, selected.setup);
        let body = lower(self, selected.body);
        let cleanup = lower(self, selected.cleanup);
        Box::new(
            tokens.with_evaluated_body(
                EvaluatedBodyRegion::captured_lifecycle(
                    SourceSite::source(seg.span),
                    setup,
                    body,
                    cleanup,
                    RegionSelection::MaySkip,
                    selected.dependencies,
                )
                .with_repetition(selected.repetition),
            ),
        )
    }

    fn prove_possible_bodies(
        &mut self,
        seg: &SegmentedCommand,
        _namespace: &str,
        tokens: &CommandTokens,
    ) -> Option<EvaluatedBodyRegion> {
        use tcl_registry::native_compilation::PossibleBodyTopology;
        let context = self.invocation_metadata_context()?;
        let (selected, entered) = if let Some(selected) =
            crate::registry_invocation::possible_body_invocation_with_metadata_context(
                self.registry,
                Some(context),
                tokens,
            ) {
            (selected, true)
        } else {
            (
                crate::registry_invocation::conditional_body_topology_advice_with_metadata_context(
                    self.registry,
                    context,
                    tokens,
                    self.source_bindings.as_ref()?,
                )?,
                false,
            )
        };
        let operands = possible_body_operands(&selected.topology);
        let conditions = possible_body_conditions(selected.dialect, self.registry, &selected);
        let mut phases = Vec::new();
        let mut conditional_sources = Vec::new();
        for &operand in &operands {
            let argument = operand.argument;
            let written = selected.effective.written_argument(argument)?;
            let word = tokens.words().get(written + 1)?;
            conditional_sources.push(self.conditional_body_source(
                tokens,
                word,
                written,
                operand,
                selected.dialect,
            ));
            let source = self
                .source_bindings
                .as_ref()
                .filter(|_| entered)
                .and_then(|bindings| {
                    if let Some(element) = operand.list_element {
                        bindings.executed_script_for_list_element(word.source().span, element)
                    } else {
                        bindings.executed_script_for_word(word.source().span)
                    }
                })
                .cloned();
            let entered = source.and_then(|source| {
                let namespace = self.source_bindings.as_ref().and_then(|bindings| {
                    bindings.executed_script_entry_namespace_key_at(
                        tokens.source_binding()?.invocation_site()?,
                        argument,
                        &source,
                    )
                })?;
                Some((source, namespace))
            });
            let script = if let Some((source, entered_namespace)) = entered {
                self.lower_possible_executed_body(source, &entered_namespace)
            } else {
                // Conditional source advice is retained separately. An absent
                // entered inventory provides no executable statements.
                Script::new()
            };
            phases.push(crate::execution_region::ExecutionPhase {
                script,
                normal: crate::execution_region::RegionTarget::Exit,
                abrupt: if matches!(selected.topology, PossibleBodyTopology::Captured(_)) {
                    crate::execution_region::RegionTarget::Exit
                } else {
                    crate::execution_region::RegionTarget::Propagate
                },
            });
        }
        if phases.is_empty()
            || (conditions.is_empty()
                && conditional_sources.iter().all(Option::is_none)
                && phases
                    .iter()
                    .all(|phase| phase.script.statements.is_empty()))
        {
            return None;
        }
        let mut region = EvaluatedBodyRegion::transparent(
            SourceSite::source(seg.span),
            Script::new(),
            vec![ExecutionRegionDependency::Dispatch(Box::new(
                tokens.source_binding()?.clone(),
            ))],
        );
        region.phases = phases;
        region.selection = RegionSelection::MaySkip;
        region.residual_effects = crate::execution_region::WrapperEffectProjection::OpaqueResidual;
        region.possible_bodies = Some(Box::new(crate::execution_region::PossibleBodyRegion {
            topology: selected.topology,
            arguments: operands.iter().map(|operand| operand.argument).collect(),
            conditional_sources,
            conditions,
        }));
        Some(region)
    }

    fn lower_possible_executed_body(
        &mut self,
        source: tcl_names::origin::ExecutedScriptSource,
        namespace: &tcl_names::namespace::SourceNamespaceKey,
    ) -> Script {
        let previous = std::mem::replace(&mut self.suppress_proc_register, true);
        let script = self.lower_executed_script_in_context(source, namespace);
        self.suppress_proc_register = previous;
        script
    }

    fn conditional_body_source(
        &self,
        tokens: &CommandTokens,
        word: &tcl_source::words::WordExpr,
        written: usize,
        operand: BodyOperand,
        dialect: Option<tcl_native_model::InvocationDialect>,
    ) -> Option<crate::execution_region::ConditionalBodySource> {
        use crate::registry_invocation::{EffectiveInvocationWord, effective_invocation_word};
        let binding = tokens.source_binding()?;
        let dialect = dialect?;
        let config = self.config.with_grammar(dialect.lexer_grammar);
        let EffectiveInvocationWord::Literal(value) =
            effective_invocation_word(word, config.escapes, dialect.word_values)
        else {
            return None;
        };
        let parent = binding.invocation_site()?.clone();
        let mut source = tcl_names::origin::ExecutedScriptSource::from_word(
            parent.clone(),
            written,
            word,
            &value,
            config,
        );
        if let Some(element) = operand.list_element {
            source = source.list_element(parent, written, element, dialect.word_values)?;
        }
        crate::execution_region::ConditionalBodySource::new(
            source,
            binding.variable_frame.clone(),
            config,
        )
    }

    fn prove_dictionary_scope(
        &mut self,
        seg: &SegmentedCommand,
        _namespace: &str,
        tokens: &CommandTokens,
    ) -> Option<EvaluatedBodyRegion> {
        use tcl_registry::dictionary_scope::{
            DictionaryScopeImplementation, DictionaryScopeSelection,
        };
        let binding = tokens.source_binding()?;
        if !binding.proved_execution_target()?.registry_backed {
            return None;
        }
        let invocation = self.resolved_metadata_invocation(tokens)?;
        let BodyExecutionSpec::DictionaryScope(spec) = invocation.facts.body_execution? else {
            return None;
        };
        let DictionaryScopeSelection::Selected(plan) = invocation.with_argument_words(|words| {
            spec.select(words.arguments(), invocation.facts.argument_offset)
        }) else {
            return None;
        };
        // Scripted wrappers need independent provider/helper closure evidence.
        if plan.implementation != DictionaryScopeImplementation::NativePrimitive {
            return None;
        }
        if let Some(lookup) = invocation
            .facts
            .native_compilation?
            .implementation_lookup(plan.dialect)
            && !binding.proves_native_implementation_lookup(&lookup)
        {
            return None;
        }
        let effective = effective_command_words(tokens)?;
        let written = effective.written_argument(plan.body_argument)?;
        let word = tokens.words().get(written + 1)?;
        let source = self
            .source_bindings
            .as_ref()?
            .executed_script_for_word(word.source().span)?
            .clone();
        let mut entry = binding.variable_context.as_ref().clone();
        if !invocation.with_argument_words(|words| {
            matches!(
                crate::dictionary_bindings::enter_dictionary_scope(
                    &mut entry,
                    &plan,
                    words.arguments(),
                    self.registry,
                    seg.span.start()
                ),
                crate::dictionary_bindings::DictionaryScopeEntry::Entered(_)
            )
        }) {
            return None;
        }
        let previous = std::mem::replace(&mut self.suppress_proc_register, true);
        let namespace = self.original_body_namespace_context(tokens, plan.body_argument, &source);
        let script = self.lower_original_body(source, namespace.as_ref());
        self.suppress_proc_register = previous;
        let scope = crate::execution_region::DictionaryScopeRegion {
            plan,
            invocation: tokens.clone(),
            arguments: (0..invocation.arguments.len())
                .map(|index| invocation.argument_literal(index))
                .collect(),
        };
        Some(EvaluatedBodyRegion::dictionary_scope(
            SourceSite::source(seg.span),
            script,
            scope,
            vec![ExecutionRegionDependency::Dispatch(Box::new(
                binding.clone(),
            ))],
        ))
    }

    fn selected_body_provider(
        &self,
        seg: &SegmentedCommand,
        tokens: &CommandTokens,
    ) -> Option<SelectedProvider<'_>> {
        let target = tokens.source_binding()?.proved_execution_target()?;
        if !target.registry_backed {
            return None;
        }
        let context = self.invocation_metadata_context()?;
        let crate::registry_invocation::RegistryInvocationResolution::Resolved(facts) =
            crate::registry_invocation::resolve_command_tokens_with_metadata_context(
                self.registry,
                Some(context),
                tokens,
            )
            .ok()?
        else {
            return None;
        };
        let BodyExecutionSpec::CapturedLifecycle(contract) = facts.body_execution? else {
            return None;
        };
        let bindings = self.source_bindings.as_ref()?;
        let loader =
            bindings.loaded_implementation_at(contract.provider.package, seg.span.start())?;
        if loader.implementation_id != contract.provider.implementation_id {
            return None;
        }
        let commands = if let Some(version) = loader.version.as_deref() {
            contract
                .provider
                .versions
                .iter()
                .find(|provider| provider.version == version)?
                .commands
                .split_whitespace()
                .collect()
        } else {
            contract.provider.common_commands()
        };
        // Helper-command closure is part of the stock implementation proof.
        if !bindings.provider_surface_untampered(
            contract.provider.package,
            contract.provider.implementation_id,
            seg.span.start(),
        ) {
            return None;
        }
        Some(SelectedProvider {
            contract: *contract,
            loader,
            commands,
            argument_offset: facts.argument_offset,
        })
    }

    fn selected_lifecycle_operands(
        &self,
        seg: &SegmentedCommand,
        tokens: &CommandTokens,
        provider: &SelectedProvider<'_>,
    ) -> Option<(BodyText, BodyText, BodyText)> {
        let contract = provider.contract;
        let effective = effective_command_words(tokens)?;
        let rules = WordValueRules::from_config(&self.config);
        let invocation = self.resolved_metadata_invocation(tokens)?;
        let values = (provider.argument_offset..invocation.arguments.len())
            .map(|index| invocation.argument_literal(index))
            .collect::<Vec<_>>();
        let words = values
            .iter()
            .map(|value| {
                value.as_deref().map_or(
                    tcl_registry::InvocationWord::Dynamic,
                    tcl_registry::InvocationWord::Literal,
                )
            })
            .collect::<Vec<_>>();
        let arguments = InvocationArguments::structured(&words).with_dialect(invocation.dialect?);
        let BodyExecutionSelection::CapturedLifecycle(selection) = contract.select(arguments)
        else {
            return None;
        };
        if contract.has_unmodelled_pre_phase_effects(arguments) {
            return None;
        }
        if arguments
            .literal_at(contract.leading_arguments)
            .is_some_and(|first| first.starts_with('-'))
        {
            for index in (contract.leading_arguments..arguments.len()).step_by(2) {
                let option = arguments.literal_at(index)?;
                if !contract.supports_option(provider.loader.version.as_deref(), option) {
                    return None;
                }
                if contract.list_valued_options.contains(&option)
                    && arguments
                        .literal_at(index + 1)
                        .is_none_or(|value| rules.split_list(value).is_err())
                {
                    return None;
                }
            }
        }
        let bindings = self.source_bindings.as_ref()?;
        let site = lifecycle_site(seg, tokens)?;
        let body = |phase, operand| {
            lifecycle_body_operand(
                bindings,
                &site,
                phase,
                tokens,
                &effective,
                operand,
                provider.argument_offset,
            )
        };
        Some((
            body(
                crate::command_binding::SourceBodyPhase::Setup,
                selection.setup,
            )?,
            body(
                crate::command_binding::SourceBodyPhase::Body,
                selection.body,
            )?,
            body(
                crate::command_binding::SourceBodyPhase::Cleanup,
                selection.cleanup,
            )?,
        ))
    }

    fn prove_captured_lifecycle(
        &self,
        seg: &SegmentedCommand,
        tokens: &CommandTokens,
    ) -> Option<SelectedLifecycle> {
        if tokens.source_binding()?.runtime_reachability()
            == crate::command_binding::SourceRuntimeReachability::Conditional
        {
            return self.prove_scoped_lifecycle(tokens);
        }
        let provider = self.selected_body_provider(seg, tokens)?;
        let (setup, body, cleanup) = self.selected_lifecycle_operands(seg, tokens, &provider)?;
        let bindings = self.source_bindings.as_ref()?;
        let hooks = provider
            .contract
            .required_absent_hooks(provider.loader.version.as_deref());
        if !hooks_are_absent(bindings, hooks, seg.span.start()) {
            return None;
        }
        let source_binding = tokens.source_binding()?;
        let wrapper_head = &source_binding.proved_execution_target()?.command;
        let mut phase_dependencies = Vec::new();
        let site = lifecycle_site(seg, tokens)?;
        // The source owner records nested dispatch in semantic execution order.
        // Earlier phases may install a hook or replace a stock helper.
        for phase in [
            crate::command_binding::SourceBodyPhase::Setup,
            crate::command_binding::SourceBodyPhase::Body,
            crate::command_binding::SourceBodyPhase::Cleanup,
        ] {
            use crate::command_binding::SourceBodyPhaseReachability;
            match bindings.lifecycle_phase_reachability_at(&site, phase) {
                SourceBodyPhaseReachability::NotEntered => {
                    phase_dependencies.push(ExecutionRegionDependency::NotEnteredPhase(phase));
                    continue;
                }
                SourceBodyPhaseReachability::MayEntered => {}
                SourceBodyPhaseReachability::Unknown => return None,
            }
            if !bindings.provider_surface_untampered_at_phase(
                provider.contract.provider.package,
                provider.contract.provider.implementation_id,
                seg.span.start(),
                phase,
            ) || !hooks
                .iter()
                .all(|hook| bindings.command_is_absent_at_phase(hook, seg.span.start(), phase))
            {
                return None;
            }
            phase_dependencies.push(ExecutionRegionDependency::PhaseDispatch {
                phase,
                binding: Box::new(bindings.invocation_at_phase(
                    wrapper_head,
                    seg.span.start(),
                    phase,
                )),
            });
        }
        let mut dependencies = vec![
            ExecutionRegionDependency::Dispatch(Box::new(source_binding.clone())),
            ExecutionRegionDependency::Provider(Box::new(provider.loader.clone())),
            ExecutionRegionDependency::Implementation(provider.loader.implementation_id.clone()),
            ExecutionRegionDependency::Package {
                name: provider.contract.provider.package.into(),
                version: provider
                    .loader
                    .version
                    .as_deref()
                    .unwrap_or("audited-stock-intersection")
                    .into(),
            },
        ];
        dependencies.extend(phase_dependencies);
        dependencies.extend(
            provider
                .commands
                .iter()
                .map(|command| ExecutionRegionDependency::Implementation((*command).into())),
        );
        dependencies.extend(
            provider
                .loader
                .optional_command_surface
                .iter()
                .cloned()
                .map(ExecutionRegionDependency::OptionalImplementation),
        );
        dependencies.extend(
            hooks
                .iter()
                .map(|hook| ExecutionRegionDependency::AbsentCommand((*hook).into())),
        );
        Some(SelectedLifecycle {
            setup,
            body,
            cleanup,
            dependencies,
            repetition: provider
                .contract
                .repetition(provider.loader.version.as_deref()),
        })
    }

    fn prove_scoped_lifecycle(&self, tokens: &CommandTokens) -> Option<SelectedLifecycle> {
        use crate::command_binding::{SourceBodyPhase, SourceBodyPhaseReachability};
        let bindings = self.source_bindings.as_ref()?;
        let advice = crate::command_binding::SourceCommandBindings::scoped_lifecycle_advice(
            tokens,
            self.registry,
        )?;
        let invocation = &advice.invocation;
        let selected_body = |phase, operand| match advice.reachability(bindings, phase) {
            SourceBodyPhaseReachability::NotEntered => Some(None),
            SourceBodyPhaseReachability::MayEntered => Some(
                advice
                    .body_source(bindings, operand)?
                    .into_source()
                    .map(|(source, namespace)| (source, Some(namespace))),
            ),
            SourceBodyPhaseReachability::Unknown => None,
        };
        let setup = selected_body(SourceBodyPhase::Setup, invocation.selection.setup)?;
        let body = selected_body(SourceBodyPhase::Body, invocation.selection.body)?;
        let cleanup = selected_body(SourceBodyPhase::Cleanup, invocation.selection.cleanup)?;
        let mut dependencies = vec![
            ExecutionRegionDependency::ConditionalDispatch {
                binding: Box::new(tokens.source_binding()?.clone()),
                frame: advice.frame().clone(),
            },
            ExecutionRegionDependency::Provider(Box::new(advice.loader.clone())),
            ExecutionRegionDependency::Implementation(advice.loader.implementation_id.clone()),
            ExecutionRegionDependency::Package {
                name: invocation.contract.provider.package.to_owned(),
                version: advice
                    .loader
                    .version
                    .as_deref()
                    .unwrap_or("audited-stock-intersection")
                    .to_owned(),
            },
        ];
        for phase in [
            SourceBodyPhase::Setup,
            SourceBodyPhase::Body,
            SourceBodyPhase::Cleanup,
        ] {
            match advice.reachability(bindings, phase) {
                SourceBodyPhaseReachability::NotEntered => {
                    dependencies.push(ExecutionRegionDependency::ConditionalNotEnteredPhase(phase));
                }
                SourceBodyPhaseReachability::MayEntered => {
                    dependencies.push(ExecutionRegionDependency::ConditionalPhaseDispatch {
                        phase,
                        binding: Box::new(advice.phase_binding(
                            bindings,
                            phase,
                            &invocation.command,
                        )?),
                        frame: advice.frame().clone(),
                    });
                }
                SourceBodyPhaseReachability::Unknown => return None,
            }
        }
        Some(SelectedLifecycle {
            setup,
            body,
            cleanup,
            dependencies,
            repetition: invocation
                .contract
                .repetition(advice.loader.version.as_deref()),
        })
    }
}

fn possible_body_conditions(
    dialect: Option<tcl_native_model::InvocationDialect>,
    registry: tcl_registry::facts::FactView<'_>,
    selected: &crate::registry_invocation::PossibleBodyInvocation,
) -> Vec<crate::execution_region::PossibleBodyCondition> {
    selected
        .condition_values
        .iter()
        .filter_map(|(argument, value)| {
            let word = selected.effective.words.get(argument + 1)?;
            let expression = value.as_ref().and_then(|value| {
                dialect.map(|dialect| {
                    crate::expr_parser::parse_expr_with_syntax_context(
                        value,
                        &dialect.expression_parse_context(registry.profile()),
                    )
                })
            });
            let expression_base = match (word, value.as_deref()) {
                (tcl_source::words::WordExpr::BracedLiteral { text, source }, Some(value))
                    if text == value
                        && source.provenance == tcl_source::words::Provenance::Source =>
                {
                    crate::lowering_hooks::word_content_base(source.span, true, text)
                }
                (tcl_source::words::WordExpr::Literal { text, source }, Some(value))
                    if text == value
                        && source.provenance == tcl_source::words::Provenance::Source =>
                {
                    Some(source.span.start())
                }
                _ => None,
            };
            Some(crate::execution_region::PossibleBodyCondition {
                argument: *argument,
                expression,
                source: word.source().clone(),
                expression_base,
            })
        })
        .collect()
}

fn possible_body_operands(
    topology: &tcl_registry::native_compilation::PossibleBodyTopology,
) -> Vec<BodyOperand> {
    use tcl_registry::native_compilation::PossibleBodyTopology;
    match topology {
        PossibleBodyTopology::Captured(selected) => vec![BodyOperand {
            argument: selected.script_at,
            list_element: None,
        }],
        PossibleBodyTopology::Sequence(indices) | PossibleBodyTopology::Alternatives(indices) => {
            indices
                .iter()
                .map(|&argument| BodyOperand {
                    argument,
                    list_element: None,
                })
                .collect()
        }
        PossibleBodyTopology::Conditional(branches) => branches
            .iter()
            .map(|&(_, argument)| BodyOperand {
                argument,
                list_element: None,
            })
            .collect(),
        PossibleBodyTopology::CaseAlternatives(operands) => operands.clone(),
        PossibleBodyTopology::Loop {
            initial, repeated, ..
        } => initial
            .iter()
            .chain(repeated)
            .map(|&argument| BodyOperand {
                argument,
                list_element: None,
            })
            .collect(),
    }
}

/// Attach a proved evaluated-body region, if any, to boxed command tokens.
#[inline(never)]
#[allow(clippy::unnecessary_box_returns)]
fn with_evaluated_region(
    tokens: Box<CommandTokens>,
    region: Option<EvaluatedBodyRegion>,
) -> Box<CommandTokens> {
    match region {
        Some(region) => Box::new(tokens.with_evaluated_body(region)),
        None => tokens,
    }
}
