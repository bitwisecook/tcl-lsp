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

//! Retain original CFG lookup holders independently of reporting procedure names.

use super::{
    Binding, BindingInvocationMetadata, BlockId, CfgFunction, HashMap, MayBinding,
    ModuleCommandBindings, nqn, source_binding, source_binding_from_original_input,
};
use crate::command_binding::ir::{
    CommandBindingSites, CommandTokens, ExecutionNamespace, Statement,
};
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::signature_scan::scope::SignatureSourceNameInput;
use tcl_names::command::BindingKind;
use tcl_names::namespace::SourceNamespaceKey;
use tcl_registry::facts::FactView;

/// Whole original invocation grammar and its separately retained lookup holder.
/// This supplies no variable activation, procedure publication or Native frame.
pub(super) struct CfgPointContext {
    pub(super) namespace: ExecutionNamespace,
    pub(super) config: Option<tcl_lexer::LexerConfig>,
    head: Option<SignatureSourceNameInput>,
    evaluated_head: Option<String>,
    logical_source_head: bool,
}

pub(super) struct CfgLookupContexts {
    points: HashMap<(BlockId, usize), CfgPointContext>,
    body: Option<CfgPointContext>,
    standalone: Option<CfgPointContext>,
}

impl CfgLookupContexts {
    pub(super) fn new(
        cfg: &CfgFunction,
        registry: FactView<'_>,
        seed: &ModuleCommandBindings,
    ) -> Self {
        let standalone = standalone_namespace(cfg).map(|namespace| CfgPointContext {
            namespace,
            config: None,
            head: None,
            evaluated_head: None,
            logical_source_head: false,
        });
        let mut points = HashMap::new();
        let mut body_namespace_valid = false;
        for (block_id, block) in &cfg.blocks {
            for (index, statement) in block.statements.iter().enumerate() {
                let Some(tokens) = CommandBindingSites::unanimous_statement_source_tokens(
                    cfg.command_binding_sites.at_span(statement.span()),
                    statement,
                ) else {
                    continue;
                };
                let Some(point) = original_point(cfg, registry, seed, tokens) else {
                    continue;
                };
                if let Some(namespace) = cfg.namespace_context.as_deref()
                    && let Some(snapshot) = tokens
                        .source_binding()
                        .and_then(|binding| binding.lookup_state.as_ref())
                {
                    body_namespace_valid |= retained_namespace(&snapshot.state, namespace);
                }
                points.insert((*block_id, index), point);
            }
        }
        let body = cfg
            .namespace_context
            .as_deref()
            .filter(|namespace| {
                cfg.executed_source.is_some()
                    && (body_namespace_valid || retained_namespace(seed, namespace))
                    && cfg
                        .facts
                        .metadata_context
                        .metadata_context(registry)
                        .is_some()
            })
            .map(|namespace| CfgPointContext {
                namespace: ExecutionNamespace::SourceContext(namespace.clone()),
                config: None,
                head: None,
                evaluated_head: None,
                logical_source_head: false,
            });
        Self {
            points,
            body,
            standalone,
        }
    }

    pub(super) fn point(&self, block: BlockId, index: usize) -> Option<&CfgPointContext> {
        self.points
            .get(&(block, index))
            .or(self.standalone.as_ref())
    }

    pub(super) fn metadata<'a>(
        cfg: &'a CfgFunction,
        registry: FactView<'_>,
    ) -> BindingInvocationMetadata<'a> {
        if matches!(
            &cfg.facts.metadata_context,
            crate::registry_invocation::OwnedInvocationMetadataContext::Standalone
        ) {
            BindingInvocationMetadata::Standalone
        } else {
            BindingInvocationMetadata::Supplied(
                cfg.facts
                    .metadata_context
                    .metadata_context(registry)
                    .and_then(crate::registry_invocation::InvocationMetadataSelection::context),
            )
        }
    }

    pub(super) fn binding_at(
        &self,
        cfg: &CfgFunction,
        state: &ModuleCommandBindings,
        block: BlockId,
        index: usize,
        command_name: &str,
    ) -> Binding {
        let point = if cfg
            .blocks
            .get(&block)
            .is_some_and(|block| index >= block.statements.len())
        {
            self.body.as_ref().or(self.standalone.as_ref())
        } else {
            self.point(block, index)
        };
        let Some(point) = point else {
            return Binding::of(BindingKind::Unknown);
        };
        let Some(namespace) = point.namespace.for_head_context(command_name) else {
            return Binding::of(BindingKind::Unknown);
        };
        let original_head =
            (point.evaluated_head.as_deref() == Some(command_name)).then_some(point.head.as_ref());
        let (proof, slots) = match original_head {
            Some(Some(input)) => {
                let Some(proof) =
                    source_binding_from_original_input(state, input, namespace.as_ref())
                else {
                    return Binding::of(BindingKind::Unknown);
                };
                let Some(paths) = state.original_command_paths_for_input(namespace.as_ref(), input)
                else {
                    return Binding::of(BindingKind::Unknown);
                };
                let Ok(slots) = state.original_source_keys_for_paths(paths) else {
                    return Binding::of(BindingKind::Unknown);
                };
                (proof, slots)
            }
            // A positive retained Logical producer has no Native naming
            // input. Its own source model remains separate from Native refusal.
            Some(None) if point.logical_source_head => (
                source_binding(state, command_name, namespace.as_ref()),
                state.source_keys(command_name, namespace.as_ref()),
            ),
            Some(None) => return Binding::of(BindingKind::Unknown),
            None => {
                // An independently requested descriptor key is not a written
                // Native name producer. Its ASCII metadata projection still
                // uses the retained exact holder and shared purpose owner.
                if !matches!(&point.namespace, ExecutionNamespace::Exact(_))
                    && !matches!(namespace.as_ref(), SourceNamespaceKey::Authored(_))
                    && (!command_name.is_ascii() || command_name.as_bytes().contains(&0))
                {
                    return Binding::of(BindingKind::Unknown);
                }
                (
                    source_binding(state, command_name, namespace.as_ref()),
                    state.source_keys(command_name, namespace.as_ref()),
                )
            }
        };
        project_binding(state, &proof, &slots)
    }
}

fn original_point(
    cfg: &CfgFunction,
    registry: FactView<'_>,
    seed: &ModuleCommandBindings,
    tokens: &CommandTokens,
) -> Option<CfgPointContext> {
    let binding = tokens.source_binding()?;
    let snapshot = binding.lookup_state.as_ref()?;
    (snapshot.state.baseline == seed.baseline
        && snapshot.state.baseline.registry_snapshot.as_ref()
            == Some(&registry.snapshot().semantic_key())
        && tokens.words_align_with_argv_text()
        && retained_namespace(&snapshot.state, &binding.lookup_namespace_key))
    .then_some(())?;
    let config = binding.original_lexer_config_for_tokens(tokens)?;
    let metadata = cfg
        .facts
        .metadata_context
        .metadata_context(registry)?
        .context();
    let supplied = metadata
        .and_then(crate::registry_invocation::InvocationMetadataContext::source_analysis_input);
    if let Some(input) = supplied {
        (input.lexer_config().nested().normalized() == config.nested().normalized())
            .then_some(())?;
    }
    let logical_source_head = supplied.is_some_and(|input| {
        input.has_logical_source_name_context()
            && snapshot
                .state
                .baseline
                .logical_source_input
                .as_ref()
                .is_some_and(|original| {
                    std::ptr::eq(
                        input.borrowed_context_registry(),
                        original.borrowed_context_registry(),
                    ) && input.analyser_profile().cache_key()
                        == original.analyser_profile().cache_key()
                        && input.unit_profile().cache_key() == original.unit_profile().cache_key()
                        && original.lexer_config().nested().normalized()
                            == config.nested().normalized()
                })
    });
    Some(CfgPointContext {
        namespace: ExecutionNamespace::SourceContext(binding.lookup_namespace_key.clone()),
        config: Some(config),
        head: binding.original_head_name_input(tokens),
        evaluated_head: binding.evaluated_command_word().map(str::to_owned),
        logical_source_head,
    })
}

fn retained_namespace(state: &ModuleCommandBindings, namespace: &SourceNamespaceKey) -> bool {
    match namespace {
        SourceNamespaceKey::Native(context) => {
            state
                .baseline
                .native_entry
                .as_ref()
                .and_then(|entry| super::runtime_entry::native_namespace_key(entry, context.token))
                .as_ref()
                == Some(namespace)
        }
        SourceNamespaceKey::Allocated { .. } => state.namespaces.contains(namespace),
        SourceNamespaceKey::Authored(_) => {
            state.baseline.native_entry.is_none()
                && !state.baseline.unknown_entry
                && (state.baseline.logical_source_input.is_some()
                    || state.baseline.execution_name_policy.is_some())
        }
    }
}

fn standalone_namespace(cfg: &CfgFunction) -> Option<ExecutionNamespace> {
    (matches!(
        &cfg.facts.metadata_context,
        crate::registry_invocation::OwnedInvocationMetadataContext::Standalone
    ) && cfg.namespace_context.is_none()
        && cfg.executed_source.is_none()
        && cfg.statement_sources.values().all(Option::is_none)
        && cfg
            .command_binding_sites
            .iter()
            .all(|site| site.source_tokens.is_none())
        && cfg
            .blocks
            .values()
            .flat_map(|block| &block.statements)
            .filter_map(Statement::tokens)
            .all(|tokens| tokens.facts.source_binding.is_none()))
    .then(|| {
        let (holder, _) = tcl_syntax::naming::key_holder_and_tail(&cfg.name);
        ExecutionNamespace::Exact(if holder.is_empty() { "::" } else { holder }.to_owned())
    })
}

fn project_binding(
    state: &ModuleCommandBindings,
    proof: &super::SourceInvocationBinding,
    slots: &[tcl_names::command::SourceCommandKey],
) -> Binding {
    let alternatives = slots
        .iter()
        .filter_map(|slot| state.bindings.get(slot))
        .flatten()
        .collect::<Vec<_>>();
    if let [MayBinding::Target(target)] = alternatives.as_slice()
        && !target.terminal
    {
        return Binding {
            kind: BindingKind::Alias,
            target: Some(nqn(&target.command)),
        };
    }
    if !slots.is_empty()
        && slots.iter().all(|slot| {
            state.binding_alternatives(slot) == super::BTreeSet::from([MayBinding::Missing])
        })
    {
        return Binding::of(BindingKind::Opaque);
    }
    if proof.unknown {
        return Binding::of(BindingKind::Unknown);
    }
    let Some(target) = proof.proved_target() else {
        return Binding::of(if proof.targets.is_empty() {
            BindingKind::Opaque
        } else {
            BindingKind::Unknown
        });
    };
    Binding {
        kind: target.kind,
        target: (!target.registry_backed).then(|| target.command.clone()),
    }
}
