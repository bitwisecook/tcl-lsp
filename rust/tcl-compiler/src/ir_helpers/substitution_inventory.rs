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

//! Original invocation inventories over a statement's own source tokens:
//! the registry facts a call resolves to and the whole substitutions it
//! evaluates, each with its selected roles.

use crate::command_binding::ir::{CommandTokens, Statement};
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::registry_invocation::ResolvedStatementInvocation;
use tcl_registry::InvocationFacts;
use tcl_registry::facts::FactView;

/// Resolve a compiler statement's source-safe word snapshot to the registry's
/// target-neutral invocation facts.
///
/// This deliberately has no fallback through `Statement::{Call,Barrier}`'s
/// lossy `command`/`args` strings: substituted and expanded words must not be
/// reinterpreted as literal Tcl values by an analysis pass.
pub(crate) fn invocation_facts(
    stmt: &Statement,
    registry: FactView<'_>,
) -> Option<Box<InvocationFacts>> {
    let (Statement::Call { tokens, .. } | Statement::Barrier { tokens, .. }) = stmt else {
        return None;
    };
    let Some(tokens) = tokens else {
        return None;
    };
    invocation_facts_from_tokens(tokens, registry)
}

/// Resolve an ordered source-word snapshot to target-neutral registry facts.
pub(crate) fn invocation_facts_from_tokens(
    tokens: &CommandTokens,
    registry: FactView<'_>,
) -> Option<Box<InvocationFacts>> {
    invocation_from_tokens(tokens, registry).map(|invocation| invocation.facts)
}

/// Reborrow the unchanged invocation's own supplied metadata; refusal is final.
fn invocation_from_tokens(
    tokens: &CommandTokens,
    registry: FactView<'_>,
) -> Option<ResolvedStatementInvocation> {
    let metadata = tokens
        .source_binding()?
        .original_source_metadata_for_advice(tokens, registry)
        .ok()?;
    crate::registry_invocation::resolved_tokens_invocation_with_metadata_context(
        registry, metadata, tokens,
    )
}

/// Whole original substitutions, including the selected expression roles.
/// An unavailable or incomplete source inventory cannot establish frame safety.
pub(crate) struct OriginalSubstitutionInvocation {
    pub(crate) invocation: Option<crate::registry_invocation::SourceNameRoleInventory>,
    pub(crate) frameless: bool,
    pub(crate) name_writes: Option<crate::ir_helpers::VariableWriteEffects>,
}

pub(crate) struct OriginalSubstitutionInventory {
    calls: Vec<OriginalSubstitutionInvocation>,
    pub(crate) unknown_residual: bool,
}
impl std::ops::Deref for OriginalSubstitutionInventory {
    type Target = [OriginalSubstitutionInvocation];
    fn deref(&self) -> &Self::Target {
        &self.calls
    }
}
impl IntoIterator for OriginalSubstitutionInventory {
    type Item = OriginalSubstitutionInvocation;
    type IntoIter = std::vec::IntoIter<Self::Item>;
    fn into_iter(self) -> Self::IntoIter {
        self.calls.into_iter()
    }
}

fn trace_substitution_fact<T>(stage: &'static str, value: Option<T>) -> Option<T> {
    static LOGS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    if value.is_none()
        && tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_VAR_ESCAPE_BODY_OWNERS").is_some()
        && LOGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 64
    {
        eprintln!("NATIVE_READONLY_FACT stage={stage} present=false");
    }
    value
}

pub(crate) fn original_substitution_invocations(
    tokens: &CommandTokens,
    registry: FactView<'_>,
) -> Option<OriginalSubstitutionInventory> {
    let _probe =
        crate::command_binding::SourceInvocationBinding::begin_original_readonly_metadata_probe();

    let binding = trace_substitution_fact("substitution.binding", tokens.source_binding())?;
    if binding.has_original_authored_source_body_name_role_owner() {
        let scope = binding.original_authored_source_body_scope_for_name_roles(tokens, registry)?;
        let receipts =
            crate::word_subst::checked_authored_source_substitution_words(tokens, registry, scope)?;
        let calls = receipts
            .iter()
            .map(|receipt| OriginalSubstitutionInvocation {
                invocation: crate::registry_invocation::original_authored_substitution_name_roles(
                    receipt, registry,
                ),
                frameless: false,
                name_writes: None,
            })
            .collect();
        return Some(OriginalSubstitutionInventory {
            calls,
            unknown_residual: true,
        });
    }
    let readonly = binding.original_logical_source_input_for_name_roles(tokens, registry);
    let calls = if let Some(input) = readonly {
        crate::word_subst::checked_original_lifted_calls_with_logical_source_input(
            tokens,
            input.lexer_config(),
            registry,
            input,
        )?
    } else {
        let metadata = trace_substitution_fact(
            "substitution.metadata",
            binding
                .original_source_metadata_for_advice(tokens, registry)
                .ok(),
        )?;
        let config = binding.original_lexer_config_for_tokens(tokens)?;
        let site = trace_substitution_fact("substitution.site", binding.invocation_site())?;
        trace_substitution_fact(
            "substitution.native_words",
            crate::registry_invocation::original_native_compiler_words(
                site.source.source_image(),
                tokens.words(),
                site.offset,
                config,
            ),
        )?;
        if let Some(metadata) =
            metadata.filter(|metadata| metadata.source_analysis_input().is_some())
        {
            trace_substitution_fact(
                "substitution.child_metadata",
                crate::word_subst::checked_original_lifted_calls_with_metadata_context(
                    tokens, config, registry, metadata,
                ),
            )?
        } else {
            let calls = crate::word_subst::checked_argument_lifted_calls(tokens, config)?;
            for parent in
                std::iter::once(tokens).chain(calls.iter().filter_map(|call| call.tokens.as_ref()))
            {
                let invocation =
                    crate::registry_invocation::original_source_name_roles(registry, parent)?;
                if invocation.has_unknown_residual()
                    || !invocation.roles_complete()
                    || invocation
                        .roles()
                        .iter()
                        .any(|(_, role)| *role == tcl_registry::ArgRole::Expr)
                {
                    return trace_substitution_fact("substitution.role_obligation", None);
                }
            }
            calls
        }
    };
    let calls = calls
        .into_iter()
        .map(|call| {
            let child = call.tokens.as_ref()?;
            let child_binding = child.source_binding()?;
            let frameless = child_binding.original_source_metadata_for_advice(child, registry)
                .ok().and_then(|metadata| {
                    crate::registry_invocation::normal_representation_invocation_with_metadata_context(
                        registry, metadata, child,
                    )
                }).is_some_and(|invocation| invocation.is_frameless_runtime());
            Some(OriginalSubstitutionInvocation {
                invocation: crate::registry_invocation::original_source_name_roles(registry, child),
                frameless,
                name_writes: crate::ir_helpers::original_invocation_possible_name_writes(child, registry),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(OriginalSubstitutionInventory {
        calls,
        unknown_residual: false,
    })
}

pub(crate) fn statement_needs_original_substitution_inventory(statement: &Statement) -> bool {
    // A literal or braced increment amount (`incr n 2`, `incr n {$k}`)
    // substitutes nothing.
    let literal_amount = matches!(
        statement,
        Statement::Incr {
            amount: Some(amount),
            amount_braced,
            ..
        } if *amount_braced || !tcl_syntax::naming::is_dynamic_word(amount)
    );
    statement.is_executable_invocation()
        && statement.synthetic_marker().is_none()
        && !literal_amount
        && !matches!(
            statement,
            Statement::AssignConst { .. }
                | Statement::NativeCall { .. }
                | Statement::Incr { amount: None, .. }
                | Statement::Return {
                    value: None,
                    expr: None,
                    ..
                }
        )
}
