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

//! A stock class definer applied to an existing source class by members that
//! only declare.

use super::{
    ModuleCommandBindings, SourceCommandBindings, SourceExecutionContext, SourceNativeInvocation,
};
use tcl_registry::{InvocationFacts, ObjectDispatchLayer};

/// The definition a closed class configuration evaluates, and the class
/// definition it configures as it stood before the configuration ran.
pub(super) struct ClosedClassConfiguration {
    pub(super) grammar: &'static tcl_registry::definer::DefinitionBodyGrammar,
    pub(super) body: tcl_names::origin::ExecutedScriptSource,
    pub(super) parameters: tcl_dialect::ParameterGrammar,
    pub(super) class: super::SourceCommandTarget,
    pub(super) receipt: super::ClassDefinitionReceipt,
    pub(super) bounded: Option<super::module_bindings::BoundedClassConstruction>,
    pub(super) tainted: bool,
    pub(super) tainted_all: bool,
    pub(super) site: tcl_names::command::CommandAllocationSite,
}

impl SourceCommandBindings {
    /// `oo::define Class {…}` or `oo::define Class member …` on a class this
    /// source declared, where every member only declares (a method, a
    /// variable, a relation). Such a definition changes that class's member
    /// tables and nothing else: no command is published, moved or deleted
    /// and no member body runs, so it completes without entering the script
    /// as an ordinary body.
    pub(super) fn closed_class_configuration(
        native: SourceNativeInvocation<'_>,
        facts: &InvocationFacts,
        state: &ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> Option<ClosedClassConfiguration> {
        let script_layout =
            super::own_object_configuration::own_object_definition_layout(native, facts)?;
        if state.has_opaque_domain()
            || state.source_step_observed()
            || state.source_execution_observed(None)
            || !native.target.registry_backed
            || !native.target.prepended.is_empty()
            || native.target.implementation_generation != 0
        {
            return None;
        }
        let target = super::own_object_configuration::configuration_target(
            facts,
            ObjectDispatchLayer::Class,
        )?;
        // A class reached through a substituted word (`oo::define $c …`) is a
        // relation a rename cannot follow; only a written name is closed.
        if !matches!(
            native.words.get(target + 1),
            Some(
                tcl_source::words::WordExpr::Literal { .. }
                    | tcl_source::words::WordExpr::BracedLiteral { .. }
            )
        ) {
            return None;
        }
        let name = native.invocation.arguments().literal_at(target)?;
        let proof = super::source_binding(state, name, &context.namespace_identity());
        let class_target = proof.proved_target()?;
        let identity = class_target.identity.as_ref()?;
        let class = state.class_definitions.get(identity)?;
        let dialect = state.baseline.dialect?;
        let construction = context.registry.native_default_construction_grammar(
            &class.factory,
            dialect,
            context.realm(),
        )?;
        let grammar = context
            .registry
            .get_for_surface(
                &native.target.command,
                dialect
                    .authoring_query()
                    .map(|query| query.with_realm(context.realm())),
            )?
            .definition_body?;
        if grammar.family != construction.family
            || !state.default_construction_dependencies_hold(construction)
        {
            return None;
        }
        let body = super::own_object_configuration::own_object_definition(
            script_layout,
            native,
            grammar,
            state,
            context.config,
        )?;
        state
            .definition_has_only_deferred_members(body.text.try_text().ok()?, construction, context)
            .then_some(())?;
        Some(ClosedClassConfiguration {
            grammar,
            body,
            parameters: dialect.parameter_grammar()?,
            class: class_target.clone(),
            receipt: class.clone(),
            bounded: state.bounded_constructions.get(identity).cloned(),
            tainted: state
                .tainted_object_dispatch
                .contains(&class_target.command),
            tainted_all: state.tainted_object_dispatch.contains("*"),
            site: tcl_names::command::CommandAllocationSite {
                source: std::sync::Arc::clone(state.current_source_origin.as_ref()?),
                offset: native.segment.span.start(),
            },
        })
    }

    /// Keep the configured class's definition with the methods it now
    /// declares, and record those declarations; a body no call reaches stays
    /// unentered, as one no configuration closed is. When the definition
    /// cannot be kept (a redefinition, a member other than a method), the
    /// declared bodies are walked as deferred roots instead.
    pub(super) fn register_closed_class_configuration(
        &mut self,
        configuration: &ClosedClassConfiguration,
        state: &mut ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) {
        if state.retain_configured_class_definition(configuration, context) {
            self.record_configured_class_method_references(configuration, state, context);
        } else {
            self.register_original_method_bodies(
                configuration.grammar,
                &configuration.body,
                state.baseline.dialect,
                configuration.parameters,
                context,
            );
        }
    }
}

/// A definer call (`oo::define`, `oo::objdefine`) whose written definition
/// holds only stock member declarations.
pub(super) struct DeclaringDefinition {
    grammar: &'static tcl_registry::definer::DefinitionBodyGrammar,
    body: tcl_names::origin::ExecutedScriptSource,
}

impl SourceCommandBindings {
    /// The definition of a definer call that cannot publish, move or delete a
    /// command, whether or not its target is known: every statement is a
    /// stock member with literal words, and none runs a script at definition
    /// time.
    pub(super) fn declaring_definition(
        native: SourceNativeInvocation<'_>,
        facts: &InvocationFacts,
        state: &ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> Option<DeclaringDefinition> {
        use super::own_object_configuration::{
            configuration_target, own_object_definition, own_object_definition_layout,
        };
        let script_layout = own_object_definition_layout(native, facts)?;
        configuration_target(facts, ObjectDispatchLayer::Class)
            .or_else(|| configuration_target(facts, ObjectDispatchLayer::Object))?;
        if state.has_opaque_domain() || !native.target.registry_backed {
            return None;
        }
        let query = state
            .baseline
            .dialect?
            .authoring_query()
            .map(|query| query.with_realm(context.realm()));
        let grammar = context
            .registry
            .get_for_surface(&native.target.command, query)?
            .definition_body?;
        let body = own_object_definition(script_layout, native, grammar, state, context.config)?;
        declares_only(grammar, body.text.try_text().ok()?, None, state, context)
            .then_some(DeclaringDefinition { grammar, body })
    }

    /// The members of whichever object the call names may have changed, and
    /// nothing else has.
    pub(super) fn register_declaring_definition(
        &mut self,
        definition: &DeclaringDefinition,
        state: &mut ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) {
        std::sync::Arc::make_mut(&mut state.object_instances).invalidate_dispatch(true);
        let dialect = state.baseline.dialect;
        if let Some(parameters) =
            dialect.and_then(tcl_native_model::InvocationDialect::parameter_grammar)
        {
            self.register_original_method_bodies(
                definition.grammar,
                &definition.body,
                dialect,
                parameters,
                context,
            );
        }
    }
}

/// `home` is the namespace a wrapper's block runs its members in, where it is
/// not the definition's own.
fn declares_only(
    grammar: &tcl_registry::definer::DefinitionBodyGrammar,
    body: &str,
    home: Option<&'static str>,
    state: &ModuleCommandBindings,
    context: SourceExecutionContext<'_>,
) -> bool {
    use tcl_registry::definer::MemberEffect;
    let dialect = state.baseline.dialect;
    let query = dialect
        .and_then(tcl_native_model::InvocationDialect::authoring_query)
        .map(|query| query.with_realm(context.realm()));
    super::module_bindings::definition_body_command_tokens(body, context.config).all(|words| {
        let words = super::source_effective_words(words.words(), dialect, None);
        let Some(literals) = words
            .iter()
            .map(|word| word.literal_bytes())
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        let Some(member) = literals
            .first()
            .and_then(|head| grammar.source_member_in(head, query))
        else {
            return false;
        };
        if !is_stock_member(grammar, member, home, query, state) {
            return false;
        }
        let nested = (member.wrapper_block_body && literals.len() == 2)
            .then(|| {
                literals
                    .get(1)
                    .and_then(|text| std::str::from_utf8(text).ok())
            })
            .flatten();
        !matches!(member.effect, MemberEffect::InitScript { .. })
            && nested.is_none_or(|nested| {
                let home = grammar
                    .is_class_receiver_wrapper(member)
                    .then_some("::oo::objdefine")
                    .or(home);
                declares_only(grammar, nested, home, state, context)
            })
    })
}

/// Whether the member's command is still the one the release starts with. A
/// program may replace it (`proc ::oo::define::method args …`), and what the
/// replacement does is unknown.
fn is_stock_member(
    grammar: &tcl_registry::definer::DefinitionBodyGrammar,
    member: &tcl_registry::definer::MemberSpec,
    home: Option<&'static str>,
    query: Option<tcl_dialect::model::SurfaceQuery<'_>>,
    state: &ModuleCommandBindings,
) -> bool {
    let Some(lookup) = grammar.definition_member_lookup(member, query) else {
        return false;
    };
    let namespace = home.unwrap_or(lookup.namespace);
    let implementation = tcl_syntax::naming::rooted_member_key(namespace, member.keyword);
    super::source_binding(state, member.keyword, namespace)
        .proved_target()
        .is_some_and(|target| {
            target.registry_backed
                && target.prepended.is_empty()
                && target.command == implementation
                && target.implementation_generation == 0
        })
}
