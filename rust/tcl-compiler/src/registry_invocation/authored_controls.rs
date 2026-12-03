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

//! Conditional source grammar retains its original header or body scope.

use super::{CommandTokens, OriginalAuthoredSourceBodyScope};
use crate::command_binding::ir_facts::CommandTokensBinding;
use std::sync::Arc;
use tcl_registry::facts::FactView;

pub(crate) struct AuthoredSourceInvocation {
    owner: AuthoredSourceOwner,
    descriptor: tcl_registry::CanonicalCommandDescriptorKey<'static>,
    hook: tcl_registry::hooks::LoweringHookId,
    roles: Vec<(usize, tcl_registry::ArgRole)>,
    traits: tcl_registry::Traits,
    conditional_loop: bool,
}

enum AuthoredSourceOwner {
    Header(Box<super::authored_source_structure::AuthoredSourceGrammar>),
    Body(Arc<OriginalAuthoredSourceBodyScope>, Box<CommandTokens>),
}

pub(crate) fn original_authored_control_invocation(
    tokens: &CommandTokens,
    registry: FactView<'_>,
) -> Option<super::SourceStructuredInvocation> {
    let binding = tokens.source_binding()?;
    let owner = if binding.has_original_authored_source_body_name_role_owner() {
        let scope = binding.original_authored_source_body_scope_for_name_roles(tokens, registry)?;
        AuthoredSourceOwner::Body(Arc::new(scope.clone()), Box::new(tokens.clone()))
    } else {
        AuthoredSourceOwner::Header(Box::new(
            super::original_authored_source_structure(tokens, registry)?
                .into_closed_source_grammar()?,
        ))
    };
    let expansion = match &owner {
        AuthoredSourceOwner::Header(grammar) => grammar.has_original_word_expansion(),
        AuthoredSourceOwner::Body(scope, tokens) => scope
            .original_words(tokens, registry)?
            .iter()
            .any(|word| word.group().expand),
    };
    if expansion {
        return None;
    }
    let (descriptor, hook, roles, traits, conditional_loop) =
        owner.with_schema(registry, |schema| {
            use tcl_registry::hooks::LoweringHookId;
            let hook = schema.facts().lowering_hook?;
            if schema.facts().arity_accepts_frozen_arguments() != Some(true) {
                return None;
            }
            let (roles, complete) = schema.authored_source_argument_roles();
            if !complete {
                return None;
            }
            let roles = roles
                .into_iter()
                .map(|(arg, role)| (schema.facts().argument_offset + usize::from(arg), role))
                .collect::<Vec<_>>();
            if !super::static_body_evaluator_is_supported(schema, hook, &roles)
                && (!matches!(
                    hook,
                    LoweringHookId::If
                        | LoweringHookId::While
                        | LoweringHookId::For
                        | LoweringHookId::Foreach
                        | LoweringHookId::Lmap
                        | LoweringHookId::Catch
                        | LoweringHookId::Try
                        | LoweringHookId::Switch
                ) || schema.semantics.frame_effect.is_some()
                    || schema.semantics.body_kind != tcl_registry::BodyKind::Plain
                    || schema.semantics.body_interpreter != tcl_registry::BodyInterpreter::Current)
            {
                return None;
            }
            for &(argument, role) in &roles {
                if role == tcl_registry::ArgRole::Body
                    && schema.authored_source_script_timing_at(argument)?
                        != tcl_registry::ScriptTiming::SameInvocation
                {
                    return None;
                }
            }
            let conditional = schema.facts().repeated_args.iter().any(|layout| {
                layout.conditional_binding && layout.role == tcl_registry::ArgRole::LoopVarList
            });
            Some((
                schema.descriptor_key(),
                hook,
                roles,
                schema.semantics.traits,
                conditional,
            ))
        })?;
    for &(argument, role) in &roles {
        if role == tcl_registry::ArgRole::Body {
            let word = owner.original_argument_word(argument)?;
            super::original_written_script_body_span(&word)?;
            owner.argument_literal(argument)?;
        }
    }
    Some(super::SourceStructuredInvocation::Authored(Box::new(
        AuthoredSourceInvocation {
            owner,
            descriptor,
            hook,
            roles,
            traits,
            conditional_loop,
        },
    )))
}

fn authored_scalar_context_is_local(
    variables: &crate::var_resolve::ResolveContext,
    scope: &OriginalAuthoredSourceBodyScope,
) -> bool {
    variables.frame_kind == crate::var_resolve::VariableFrameKind::Local
        && variables
            .execution_name_policy
            .is_none_or(|policy| scope.retains_authored_source_name_policy(policy))
        && variables.interpreter.is_none()
        && variables.execution.is_none()
        && variables.hosted_execution_context.is_none()
        && !variables.dynamic_bindings
        && !variables.dynamic_traces
        && variables.globals.is_empty()
        && variables.ns_vars.is_empty()
        && variables.upvar_aliases.is_empty()
        && variables.instance_vars.is_empty()
        && variables.alias_bindings.is_empty()
        && variables.namespace_alias_bindings.is_empty()
        && variables.name_alias_bindings.is_empty()
        && variables.namespace_name_alias_bindings.is_empty()
        && variables.traced.is_empty()
        && variables.trace_registrations.is_empty()
        && variables.untracked_traces.is_empty()
        && variables.possible_trace_registrations.is_empty()
}

/// Scalar syntax from the exact Standalone declaration lookup and held body.
/// It supplies analytical source operations, never a completed Native handler.
pub(crate) fn original_authored_scalar_invocation(
    tokens: &CommandTokens,
    registry: FactView<'_>,
) -> Option<AuthoredSourceInvocation> {
    let binding = tokens.source_binding()?;
    let scope = binding.original_authored_scalar_body_scope(tokens, registry)?;
    let words = scope.original_words(tokens, registry)?;
    if words.iter().any(|word| word.group().expand) {
        return None;
    }
    let advice = binding.original_authored_declaration_scalar_layout(tokens, registry)?;
    if advice.has_unclosed_source_coverage()
        || scope.has_unclosed_declaration_source_coverage()
        || advice.namespace() != scope.namespace()
    {
        return None;
    }
    let variables = advice.original_variable_context();
    if !authored_scalar_context_is_local(variables, scope) {
        return None;
    }
    let frame_local = |name: &[u8]| {
        scope
            .original_word_dialect()
            .and_then(|dialect| dialect.variable_lookup_policy)
            .map_or_else(
                || tcl_syntax::naming::source_variable_name_is_frame_local_for_all_policies(name),
                |policy| tcl_syntax::naming::source_variable_name_is_frame_local(name, policy),
            )
    };
    let selected = super::resolve_original_source_layout(registry, None, tokens, &advice)?;
    let owner = AuthoredSourceOwner::Body(Arc::new(scope.clone()), Box::new(tokens.clone()));
    let (descriptor, hook, roles, traits) = owner.with_schema(registry, |schema| {
        use tcl_registry::hooks::LoweringHookId;
        let facts = schema.facts();
        let hook = facts.lowering_hook?;
        if facts.descriptor_key() != selected.facts.descriptor_key()
            || !matches!(hook, LoweringHookId::Set | LoweringHookId::Return)
            || facts.arity_accepts_frozen_arguments() != Some(true)
            || schema.semantics.frame_effect.is_some()
            || schema.semantics.body_kind != tcl_registry::BodyKind::Plain
            || schema.semantics.body_interpreter != tcl_registry::BodyInterpreter::Current
        {
            return None;
        }
        let (roles, complete) = schema.authored_source_argument_roles();
        if !complete {
            return None;
        }
        let roles = roles
            .into_iter()
            .map(|(ordinal, role)| (facts.argument_offset + usize::from(ordinal), role))
            .collect::<Vec<_>>();
        if hook == LoweringHookId::Set {
            if words.len() != 3
                || facts.argument_offset != 0
                || !roles.contains(&(0, tcl_registry::ArgRole::VarWrite))
            {
                return None;
            }
            let name = owner.argument_literal(0)?;
            if name.as_bytes().contains(&0)
                || tcl_syntax::naming::split_element_ref(&name).is_some()
                || !frame_local(name.as_bytes())
            {
                return None;
            }
            owner.argument_literal(1)?;
        } else {
            if words.len() != 2 || facts.argument_offset != 0 {
                return None;
            }
            if owner.argument_literal(0).is_none() {
                let word = words.get(1)?;
                let reference =
                    tcl_lexer::word_parts::whole_var_ref(word.bytes(), word.config()).ok()??;
                if reference.index.is_some()
                    || reference.name.contains(&0)
                    || tcl_syntax::naming::split_element_ref_bytes(reference.name).is_some()
                    || !frame_local(reference.name)
                {
                    return None;
                }
            }
        }
        Some((
            schema.descriptor_key(),
            hook,
            roles,
            schema.semantics.traits,
        ))
    })?;
    Some(AuthoredSourceInvocation {
        owner,
        descriptor,
        hook,
        roles,
        traits,
        conditional_loop: false,
    })
}

impl AuthoredSourceOwner {
    fn with_schema<T>(
        &self,
        registry: FactView<'_>,
        apply: impl FnOnce(&tcl_registry::ResolvedInvocation<'_, '_>) -> Option<T>,
    ) -> Option<T> {
        match self {
            Self::Header(owner) => owner.with_source_schema(registry, apply),
            Self::Body(scope, tokens) => scope.with_source_schema(tokens, registry, apply),
        }
    }
    fn original_argument_word(&self, argument: usize) -> Option<tcl_lexer::NativeWord> {
        match self {
            Self::Header(owner) => owner.original_argument_word(argument).cloned(),
            Self::Body(scope, tokens) => scope
                .original_words(tokens, scope.registry())?
                .get(argument.checked_add(1)?)
                .cloned(),
        }
    }
    fn argument_literal(&self, argument: usize) -> Option<String> {
        let word = self.original_argument_word(argument)?;
        let value = tcl_syntax::word_rules::original_static_word_unicode_value(&word)?;
        String::from_utf8(value).ok()
    }
}

impl AuthoredSourceInvocation {
    // Exact scalar source identity under the held authored procedure body.
    // The boolean distinguishes a source definition from a source read.
    pub(crate) fn scalar_source_variable(
        &self,
        registry: FactView<'_>,
    ) -> Option<(
        crate::signature_scan::variable_symbol::SignatureSourceVariableSymbol,
        String,
        bool,
    )> {
        use crate::signature_scan::scope::SignatureSourceNameInput;
        use tcl_names::word::SignatureSourceNameKey;
        let AuthoredSourceOwner::Body(scope, tokens) = &self.owner else {
            return None;
        };
        let frame =
            crate::command_binding::SourceOriginalVariableFrame::from_authored_scalar_source(
                tokens, registry,
            )?;
        let policy = scope.scalar_name_policy()?;
        let word = self.owner.original_argument_word(0)?;
        let rules = tcl_syntax::word_rules::WordValueRules::from_config(&word.config());
        let definition = self.hook == tcl_registry::hooks::LoweringHookId::Set;
        let input = if definition {
            SignatureSourceNameInput::OriginalWord(
                SignatureSourceNameKey::from_original_logical_source_word(&word, rules, policy)?,
            )
        } else {
            // A literal return has no source variable read.
            self.owner.argument_literal(0).is_none().then_some(())?;
            let arena = word.executable_parts();
            let root = crate::signature_scan::variable_name::SignatureSourceVariableRoot::from_original_logical_source_executable(
                arena, word.image(), word.config(), word.span(), rules, policy,
            )?;
            (!root.is_separate_array_root()).then_some(())?;
            SignatureSourceNameInput::OriginalVariableRoot(root)
        };
        let name = String::from_utf8(input.bytes().to_vec()).ok()?;
        let symbol =
            crate::signature_scan::variable_symbol::SignatureSourceVariableSymbol::from_original_local_input(
                &input,
                frame,
                tcl_core_types::NameBytes::from(input.bytes()),
            );
        Some((symbol, name, definition))
    }

    pub(crate) fn descriptor_key(&self) -> tcl_registry::CanonicalCommandDescriptorKey<'_> {
        match &self.owner {
            AuthoredSourceOwner::Header(owner) => owner.descriptor_key(),
            AuthoredSourceOwner::Body(..) => self.descriptor,
        }
    }
    pub(crate) fn canonical_command(&self) -> &str {
        match &self.owner {
            AuthoredSourceOwner::Header(owner) => owner.canonical_command(),
            AuthoredSourceOwner::Body(..) => self.descriptor.label(),
        }
    }
    pub(crate) fn lowering_hook(&self) -> Option<tcl_registry::hooks::LoweringHookId> {
        match &self.owner {
            AuthoredSourceOwner::Header(owner) => owner.lowering_hook(),
            AuthoredSourceOwner::Body(..) => Some(self.hook),
        }
    }
    pub(crate) fn written_roles(&self) -> Vec<(usize, tcl_registry::ArgRole)> {
        self.roles.clone()
    }
    pub(crate) fn argument_literal(&self, argument: usize) -> Option<String> {
        self.owner.argument_literal(argument)
    }
    pub(crate) fn traits(&self) -> tcl_registry::Traits {
        match &self.owner {
            AuthoredSourceOwner::Header(owner) => owner.traits(),
            AuthoredSourceOwner::Body(..) => self.traits,
        }
    }
    pub(crate) fn loop_bindings_conditional(&self) -> bool {
        match &self.owner {
            AuthoredSourceOwner::Header(owner) => owner.loop_bindings_conditional(),
            AuthoredSourceOwner::Body(..) => self.conditional_loop,
        }
    }
    pub(crate) fn with_source_schema<T>(
        &self,
        registry: FactView<'_>,
        apply: impl FnOnce(&tcl_registry::ResolvedInvocation<'_, '_>) -> Option<T>,
    ) -> Option<T> {
        self.owner.with_schema(registry, |schema| {
            (schema.descriptor_key() == self.descriptor).then_some(())?;
            apply(schema)
        })
    }
}
