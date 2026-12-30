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

//! Original source owners for procedure-effect summary selection.

use std::hash::{Hash, Hasher};
use std::sync::Arc;
use tcl_binding::command_binding::SourceOriginLexical;
use tcl_binding::command_binding::ir::{CommandTokens, Module, ProcedureId};
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_registry::facts::FactView;

/// The actual Module issuing summary coordinates and original call receipts.
/// Unavailable ownership cannot select a procedure. Raw memo identity retains
/// this owner; certified registry-only templates independently omit it.
#[derive(Debug, Clone, Default)]
pub struct OriginalProcedureSummaryOwners(Option<Arc<Module>>);
impl PartialEq for OriginalProcedureSummaryOwners {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(left), Some(right)) => Arc::ptr_eq(left, right),
            (None, None) => true,
            _ => false,
        }
    }
}
impl Eq for OriginalProcedureSummaryOwners {}
impl Hash for OriginalProcedureSummaryOwners {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.as_ref().map(Arc::as_ptr).hash(state);
    }
}
impl OriginalProcedureSummaryOwners {
    /// Retain the unchanged source Module and its real issued body coordinates.
    #[must_use]
    pub fn for_module(module: &Module, registry: FactView<'_>) -> Self {
        Self(
            module
                .facts
                .retained_source_bindings
                .as_ref()
                .filter(|owner| owner.matches_module(module, registry))
                .map(|_| Arc::new(module.clone())),
        )
    }

    pub(super) fn module(&self, registry: FactView<'_>) -> Option<&Module> {
        let module = self.0.as_deref()?;
        module
            .facts
            .retained_source_bindings
            .as_ref()?
            .matches_module(module, registry)
            .then_some(module)
    }

    /// Whether the words of `tokens` always fail before its command runs.
    pub(super) fn never_runs(&self, tokens: &CommandTokens, registry: FactView<'_>) -> bool {
        self.module(registry).is_some_and(|module| {
            module
                .facts
                .retained_source_bindings
                .as_ref()
                .is_some_and(|owner| owner.words_always_fail(module, registry, tokens))
        })
    }

    pub(super) fn calls(
        &self,
        tokens: &CommandTokens,
        registry: FactView<'_>,
    ) -> Option<
        Vec<(
            ProcedureId,
            tcl_binding::registry_invocation::EffectiveCommandWords,
        )>,
    > {
        let binding = tokens.source_binding()?;
        let module = self.module(registry);
        if self.never_runs(tokens, registry) {
            return Some(Vec::new());
        }
        let metadata = match module {
            Some(module) => {
                binding.original_invocation_metadata_for_module(tokens, module, registry)?
            }
            None => binding
                .original_source_metadata_for_advice(tokens, registry)
                .ok()??,
        };
        if binding.original_invocation_source_purpose(tokens, metadata, registry)?
            == tcl_binding::native::OriginalInvocationSourcePurpose::Logical
        {
            if tcl_binding::native::original_logical_operation_invocation_with_metadata_context(
                registry, metadata, tokens,
            )
            .is_some()
            {
                return Some(Vec::new());
            }
            return tcl_binding::native::original_logical_procedure_calls_for_module(
                tokens, module?, registry,
            )?
            .into_iter()
            .map(|call| Some((call.id(), call.effective_arguments().clone())))
            .collect();
        }
        let head = original_head(tokens)?;
        let lookup = binding.lookup_command_word(&head);
        if lookup.unknown || lookup.may_be_absent || lookup.targets.is_empty() {
            return None;
        }
        lookup
            .targets
            .iter()
            .filter(|target| !target.registry_backed)
            .map(|target| {
                let module = module?;
                let (id, _) = module
                    .original_source_procedure_for_target(target)
                    .or_else(|| module.recovered_procedure_for_target(target))?;
                Some((
                    id,
                    tcl_binding::registry_invocation::effective_words_for_target(tokens, target)?,
                ))
            })
            .collect()
    }

    /// Body dependencies never provide the stronger call's argument model.
    pub(super) fn may_calls(
        &self,
        tokens: &CommandTokens,
        registry: FactView<'_>,
    ) -> Option<tcl_binding::native::OriginalProcedureMayDependencies> {
        if let Some(calls) = self.calls(tokens, registry) {
            return Some(tcl_binding::native::OriginalProcedureMayDependencies {
                bodies: calls.into_iter().map(|(id, _)| id).collect(),
                unknown_alternatives: false,
            });
        }
        tcl_binding::native::original_logical_procedure_may_dependencies_for_module(
            tokens,
            self.module(registry)?,
            registry,
        )
    }

    pub(super) fn children(
        &self,
        tokens: &CommandTokens,
        registry: FactView<'_>,
    ) -> Option<Vec<CommandTokens>> {
        let binding = tokens.source_binding()?;
        let metadata = match self.module(registry) {
            Some(module) => {
                tcl_binding::registry_invocation::InvocationMetadataContext::for_module(
                    registry, module,
                )?
            }
            None => binding
                .original_source_metadata_for_advice(tokens, registry)
                .ok()??,
        };
        let config = binding.original_lexer_config_for_tokens(tokens)?;
        tcl_binding::word_subst::checked_original_lifted_calls_with_metadata_context(
            tokens, config, registry, metadata,
        )?
        .into_iter()
        .map(|call| call.tokens)
        .collect()
    }
}

pub(super) fn original_head(tokens: &CommandTokens) -> Option<String> {
    let binding = tokens.source_binding()?;
    let site = binding.invocation_site()?;
    let config = binding.original_lexer_config_for_tokens(tokens)?;
    let original = site
        .source
        .original_lexical_command(tokens.words(), site.offset, config)?;
    let bytes = match tcl_syntax::word_rules::original_static_word_source_bytes(
        original.native_words().first()?,
    ) {
        Some(bytes) => bytes,
        // A script evaluated from a value has no Document channel; its head
        // is the binding's own original name input.
        None => binding
            .original_written_name_input(tokens, 0)?
            .bytes()
            .to_vec(),
    };
    String::from_utf8(bytes).ok()
}
