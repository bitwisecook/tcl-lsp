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

//! Original Logical procedure allocation and argument correspondence.

use crate::command_binding::ModuleInvocationSource;
use crate::command_binding::ir;
use crate::command_binding::ir::CommandTokens;
use crate::command_binding::ir::Module;
use crate::command_binding::ir::Procedure;
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::command_binding::ir_facts::ModuleBinding;
use tcl_registry::facts::FactView;
use tcl_source::words::WordExpr;
use tcl_syntax::formal_params::FormalArgumentCountShape;

/// A conditional source call joined to its genuine original declaration.
/// Logical and authored-simulation issuers retain separate applicability;
/// this argument/count model grants no Native invocation, frame or completion.
#[doc(hidden)]
pub struct OriginalSourceProcedureCall<'a> {
    id: ir::ProcedureId,
    procedure: &'a Procedure,
    arguments: super::EffectiveCommandWords,
    count: Option<FormalArgumentCountShape>,
}

impl<'a> OriginalSourceProcedureCall<'a> {
    #[doc(hidden)]
    pub const fn id(&self) -> ir::ProcedureId {
        self.id
    }

    pub(crate) const fn procedure(&self) -> &'a Procedure {
        self.procedure
    }

    /// Read the same retained effective argv, including original captured operands.
    #[doc(hidden)]
    pub const fn effective_arguments(&self) -> &super::EffectiveCommandWords {
        &self.arguments
    }

    pub(crate) fn argument_count(&self) -> Option<usize> {
        if self
            .arguments
            .words
            .iter()
            .any(|word| matches!(word, WordExpr::Expand { .. }))
        {
            return None;
        }
        self.arguments.words.len().checked_sub(1)
    }

    #[doc(hidden)]
    pub fn accepts_arguments(&self) -> bool {
        self.argument_count()
            .is_some_and(|count| self.count.is_some_and(|shape| shape.accepts(count)))
    }
}

/// Match all conditional target allocations against the retained Module's
/// exact original header/body inventory. Neither reported names nor a later
/// equal source offset select a declaration. Captured operands use the shared
/// post-binding argv owner; their values are not re-evaluated at this call.
#[doc(hidden)]
#[must_use]
pub fn original_logical_procedure_calls_for_module<'a>(
    tokens: &CommandTokens,
    module: &'a Module,
    registry: FactView<'_>,
) -> Option<Vec<OriginalSourceProcedureCall<'a>>> {
    let binding = tokens.source_binding()?;
    let metadata = binding.original_invocation_metadata_for_module(tokens, module, registry)?;
    if binding.original_invocation_source_purpose(tokens, metadata, registry)?
        != crate::command_binding::OriginalInvocationSourcePurpose::Logical
    {
        return None;
    }
    let targets = binding
        .original_logical_procedure_call_targets(tokens, metadata.source_analysis_input()?)?;
    if targets.is_empty() {
        return None;
    }
    original_procedure_calls_for_targets(tokens, module, &targets, |procedure| {
        original_procedure_formal_count_shape(module, procedure, registry)
    })
}

/// A source calling template under an explicitly authored naming simulation.
/// It never selects Native dispatch, compiler entry, a frame or completion.
#[doc(hidden)]
#[must_use]
pub fn original_authored_procedure_calls_for_module<'a>(
    tokens: &CommandTokens,
    module: &'a Module,
    registry: FactView<'_>,
) -> Option<Vec<OriginalSourceProcedureCall<'a>>> {
    use tcl_syntax::naming::NamePolicyAuthority;
    if module.source_entry().native_entry.is_some()
        || module.source_entry().hosted_execution_context.is_some()
        || module
            .source_entry()
            .options()
            .execution_name_policy()?
            .native_recipe()?
            .authority()
            != NamePolicyAuthority::AuthoredSimulation
    {
        return None;
    }
    let binding = tokens.source_binding()?;
    binding.original_invocation_metadata_for_module(tokens, module, registry)?;
    let advice = binding.declaration_call_layout_advice(tokens)?;
    if !advice.source_targets_are_closed()
        || advice.targets().is_empty()
        || advice.targets().iter().any(|target| {
            target.registry_backed
                || target.kind != tcl_names::command::BindingKind::Proc
                || target.implementation_allocation.is_none()
        })
    {
        return None;
    }
    original_procedure_calls_for_targets(tokens, module, advice.targets(), |procedure| {
        // The declaration's own formals say which positions have a default
        // and whether the last is `args`; a name inventory alone would
        // require every position.
        if let Some(shape) = original_procedure_formal_count_shape(module, procedure, registry) {
            return Some(shape);
        }
        let arguments =
            crate::command_binding::argument_slots::OriginalDeclaredProcedureArgumentSlots::from_module(
                module, procedure,
            )?;
        Some(tcl_syntax::formal_params::formal_argument_count_shape(
            arguments.arguments().names().iter().map(|_| (false, false)),
            module.parameter_grammar()?,
        ))
    })
}

/// Unproved runtime applicability retained by the source calling template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OriginalAuthoredBodyCallObligation {
    BodyEntry,
    ActualLookup,
    ObserverApplicability,
}

/// The source-only call set retains obligations independently of its original
/// declaration/formal correspondence. It grants no successful runtime action.
#[doc(hidden)]
pub struct OriginalAuthoredBodyProcedureCalls<'a> {
    calls: Vec<OriginalSourceProcedureCall<'a>>,
    obligations: [OriginalAuthoredBodyCallObligation; 3],
}
impl<'a> OriginalAuthoredBodyProcedureCalls<'a> {
    pub(crate) fn calls(&self) -> &[OriginalSourceProcedureCall<'a>] {
        &self.calls
    }
    pub(crate) fn obligations(&self) -> &[OriginalAuthoredBodyCallObligation] {
        &self.obligations
    }
}

/// Report-only calling template inside an authentic readonly Authored body.
/// The exact retained declaration row supplies conditional source targets; its
/// original source formals supply arity independently of Native formal slots.
/// No reached lookup, successful activation, frame or observer closure follows.
#[doc(hidden)]
#[must_use]
pub fn original_authored_body_procedure_calls_for_module<'a>(
    tokens: &CommandTokens,
    module: &'a Module,
    registry: FactView<'_>,
) -> Option<OriginalAuthoredBodyProcedureCalls<'a>> {
    use tcl_syntax::naming::NamePolicyAuthority;
    if module.source_entry().native_entry.is_some()
        || module.source_entry().hosted_execution_context.is_some()
        || module
            .source_entry()
            .options()
            .execution_name_policy()?
            .native_recipe()?
            .authority()
            != NamePolicyAuthority::AuthoredSimulation
    {
        return None;
    }
    let retained = module.facts.retained_source_bindings.as_deref()?;
    let positioned = retained.positioned_for_module(module, registry)?;
    retained
        .owns_original_analysis_attachment(tokens)
        .then_some(())?;
    let binding = tokens.source_binding()?;
    // A stronger retained point/declaration owner keeps its terminal purpose.
    if binding.has_original_source_layout_owner() {
        return None;
    }
    let scope = binding.original_authored_source_body_scope_for_name_roles(tokens, registry)?;
    scope.matches_module(module).then_some(())?;
    let original = scope.original_words(tokens, registry)?;
    if original.iter().any(|word| word.group().expand) {
        return None;
    }
    let mut owners = module
        .facts
        .original_authored_declaration_body_units
        .iter()
        .filter(|(id, card)| {
            let Some(procedure) = module.body_units.get(id) else {
                return false;
            };
            if !module.procedure_ids.owns(**id)
                || !card.matches_procedure(module, procedure)
                || !card.owns_original_source_scope(scope)
                || !retained.matches_original_procedure_summary(**id, procedure)
            {
                return false;
            }
            let mut held = false;
            ir::for_each_statement(&procedure.body, &mut |statement| {
                held |= statement
                    .tokens()
                    .is_some_and(|actual| std::ptr::eq(actual, tokens));
            });
            held
        });
    owners.next()?;
    owners.next().is_none().then_some(())?;
    // Reborrow the already retained actual source row, exactly as the scalar
    // source producer does. This clone is private to this readonly call receipt.
    let declared =
        positioned.original_authored_declaration_source_tokens(tokens, scope, registry)?;
    let advice = declared
        .source_binding()?
        .declaration_call_layout_advice(&declared)?;
    let targets = advice.original_authored_source_targets(&declared, registry)?;
    if targets.is_empty() {
        return None;
    }
    let calls = original_procedure_calls_for_targets(&declared, module, targets, |procedure| {
        let mut originals = module
            .facts
            .original_authored_declaration_body_units
            .iter()
            .filter_map(|(id, card)| {
                let actual = module.body_units.get(id)?;
                std::ptr::eq(actual, procedure).then_some(card)
            });
        let card = originals.next()?;
        originals.next().is_none().then_some(())?;
        card.original_argument_count_shape(module, procedure)
    })?;
    Some(OriginalAuthoredBodyProcedureCalls {
        calls,
        obligations: [
            OriginalAuthoredBodyCallObligation::BodyEntry,
            OriginalAuthoredBodyCallObligation::ActualLookup,
            OriginalAuthoredBodyCallObligation::ObserverApplicability,
        ],
    })
}

/// Possible body identities from the original invocation's checked source lookup.
/// This supplies source reachability only, never dispatch, argument or Native grants.
#[doc(hidden)]
#[must_use]
pub fn original_source_procedure_ids_for_word_for_module(
    tokens: &CommandTokens,
    word: &str,
    module: &Module,
    registry: FactView<'_>,
) -> Option<Vec<ir::ProcedureId>> {
    let binding = tokens.source_binding()?;
    binding.original_invocation_metadata_for_module(tokens, module, registry)?;
    let lookup = binding.lookup_command_word(word);
    if lookup.unknown || lookup.may_be_absent || lookup.targets.is_empty() {
        return None;
    }
    let mut ids = Vec::new();
    for target in &lookup.targets {
        let (id, procedure) = module.original_source_procedure_for_target(target)?;
        if !module
            .facts
            .retained_source_bindings
            .as_ref()?
            .matches_original_procedure_summary(id, procedure)
        {
            return None;
        }
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Some(ids)
}

/// Source-selected body calls with the same original captured argv; no Native grant.
#[doc(hidden)]
#[must_use]
pub fn original_source_procedure_calls_for_word_for_module<'a>(
    tokens: &CommandTokens,
    word: &str,
    module: &'a Module,
    registry: FactView<'_>,
) -> Option<Vec<OriginalSourceProcedureCall<'a>>> {
    let binding = tokens.source_binding()?;
    binding.original_invocation_metadata_for_module(tokens, module, registry)?;
    let lookup = binding.lookup_command_word(word);
    if lookup.unknown || lookup.may_be_absent || lookup.targets.is_empty() {
        return None;
    }
    original_procedure_calls_for_targets(tokens, module, &lookup.targets, |procedure| {
        original_procedure_formal_count_shape(module, procedure, registry)
    })
}

fn original_procedure_calls_for_targets<'a>(
    tokens: &CommandTokens,
    module: &'a Module,
    targets: &[crate::command_binding::SourceCommandTarget],
    count_for_procedure: impl Fn(&Procedure) -> Option<FormalArgumentCountShape>,
) -> Option<Vec<OriginalSourceProcedureCall<'a>>> {
    targets
        .iter()
        .map(|target| {
            let (id, procedure) = module.original_source_procedure_for_target(target)?;
            if !module
                .facts
                .retained_source_bindings
                .as_ref()?
                .matches_original_procedure_summary(id, procedure)
            {
                return None;
            }
            let count = count_for_procedure(procedure);
            let arguments = super::effective_words_for_target(tokens, target)?;
            Some(OriginalSourceProcedureCall {
                id,
                procedure,
                arguments,
                count,
            })
        })
        .collect()
}

/// Descriptive formal count shape from the same original declaration and
/// independently selected parameter/list grammar. This supplies no argument
/// values, local cells, activation or successful procedure completion.
#[doc(hidden)]
#[must_use]
pub fn original_procedure_formal_count_shape(
    module: &Module,
    procedure: &Procedure,
    registry: FactView<'_>,
) -> Option<FormalArgumentCountShape> {
    let (parameters, grammar) = original_procedure_parameters(module, procedure, registry)?;
    Some(tcl_syntax::formal_params::formal_argument_count_shape(
        parameters.iter().map(|parameter| {
            (
                tcl_syntax::formal_params::is_variadic_formal_name(&parameter.name),
                parameter.default.is_some(),
            )
        }),
        grammar,
    ))
}

/// Names bound as direct local scalars under every accepted formal branch of
/// the conditional Logical model. The selected binding planner retains Jim
/// defaults/rest names and caller links; links and nonlocal/element destinations
/// cannot borrow this scalar no-error model. Native activation stays separate.
#[doc(hidden)]
#[must_use]
pub fn original_procedure_scalar_bindings(
    module: &Module,
    procedure: &Procedure,
    registry: FactView<'_>,
) -> Option<std::collections::HashSet<String>> {
    use tcl_syntax::formal_params::FormalArgumentBinding as Binding;
    let (parameters, grammar) = original_procedure_parameters(module, procedure, registry)?;
    let shape = tcl_syntax::formal_params::formal_argument_count_shape(
        parameters.iter().map(|parameter| {
            (
                tcl_syntax::formal_params::is_variadic_formal_name(&parameter.name),
                parameter.default.is_some(),
            )
        }),
        grammar,
    );
    let mut common: Option<std::collections::HashSet<String>> = None;
    // The planner's branches depend on the supplied fixed positions. One extra
    // position covers the variadic branch; further surplus changes only its list
    // contents, which this source name-purpose query never reads.
    for count in 0..=parameters.len().checked_add(1)? {
        if !shape.accepts(count) {
            continue;
        }
        let mut names = std::collections::HashSet::new();
        for binding in
            tcl_syntax::formal_params::bind_formal_arguments(&parameters, count, grammar).ok()?
        {
            let name = match binding {
                Binding::Value { parameter, .. } | Binding::Default { parameter } => {
                    parameters.get(parameter)?.name.clone()
                }
                Binding::Rest { name, .. } => name,
                Binding::CallerLink { .. } => return None,
            };
            if name.is_empty()
                || tcl_syntax::naming::is_qualified(name.as_bytes())
                || tcl_syntax::naming::split_element_ref_bytes(name.as_bytes()).is_some()
            {
                return None;
            }
            names.insert(name);
        }
        if let Some(common) = &mut common {
            common.retain(|name| names.contains(name));
        } else {
            common = Some(names);
        }
    }
    common
}

#[doc(hidden)]
#[must_use]
pub fn original_procedure_parameters(
    module: &Module,
    procedure: &Procedure,
    registry: FactView<'_>,
) -> Option<(
    Vec<tcl_syntax::formal_params::FormalParameter>,
    tcl_dialect::ParameterGrammar,
)> {
    let retained = module.facts.retained_source_bindings.as_ref()?;
    let mut owners = module
        .original_source_procedure_bodies()
        .filter(|(_, current)| std::ptr::eq(*current, procedure));
    let (id, _) = owners.next()?;
    if owners.next().is_some()
        || !retained.matches_module(module, registry)
        || !retained.matches_original_procedure_summary(*id, procedure)
        || !matches!(
            module.original_invocation_source_purpose(
                registry,
                super::InvocationMetadataContext::for_module(registry, module)?,
            ),
            // The declaration's own formal list, read strictly: a release
            // unit's authored model retains it as a Logical unit does.
            Some(
                crate::command_binding::OriginalInvocationSourcePurpose::Logical
                    | crate::command_binding::OriginalInvocationSourcePurpose::AuthoredSimulation
            )
        )
    {
        return None;
    }
    let grammar = module.parameter_grammar()?;
    let parameters = crate::signature_scan::params::parse_param_list_strict_in(
        &procedure.params_raw,
        module.word_values(),
        grammar,
    )
    .ok()?;
    if !parameters
        .iter()
        .map(|parameter| &parameter.name)
        .eq(procedure.params.iter())
    {
        return None;
    }
    Some((parameters, grammar))
}

/// Possible original body-summary dependencies, separate from a selected call.
/// Open alternatives cannot supply a return value, argument binder or call edge.
#[doc(hidden)]
pub struct OriginalProcedureMayDependencies {
    pub(crate) bodies: Vec<ir::ProcedureId>,
    pub(crate) unknown_alternatives: bool,
}

fn original_logical_summary_body_purpose_matches(
    module: &Module,
    id: &ir::ProcedureId,
    procedure: &Procedure,
) -> bool {
    match procedure.body_kind {
        ir::ProcedureBodyKind::Named => module.procedures.get(id) == Some(procedure),
        ir::ProcedureBodyKind::OriginalDeclaration => module
            .facts
            .original_logical_declaration_body_units
            .get(id)
            .is_some_and(|card| card.matches_procedure(module, procedure)),
        _ => false,
    }
}

/// Possible Logical body dependencies under an authentic original source scope.
/// Namespace/name coordinates select only current Module-issued source bodies;
/// unknown alternatives remain and no argv binder, call or return is supplied.
#[doc(hidden)]
#[must_use]
pub fn original_logical_procedure_may_dependencies_for_module(
    tokens: &CommandTokens,
    module: &Module,
    registry: FactView<'_>,
) -> Option<OriginalProcedureMayDependencies> {
    let input = module.source_metadata_input.as_ref()?;
    if !input.has_logical_source_name_context()
        || module.source_entry().native_entry.is_some()
        || module.source_entry().hosted_execution_context.is_some()
        || module.source_entry().unknown_entry
        || tokens.synthetic.is_some()
        || !tokens.original_words_match_argv_text()
    {
        return None;
    }
    super::InvocationMetadataContext::for_module(registry, module)?;
    let retained = module.facts.retained_source_bindings.as_ref()?;
    let positioned = retained.positioned_for_module(module, registry)?;
    let binding = tokens.source_binding()?;
    let mut is_retained = false;
    let mut pending = Vec::new();
    for (id, procedure) in module.original_source_procedure_bodies() {
        if retained.matches_original_procedure_summary(*id, procedure) {
            pending.push(&procedure.body);
        }
    }
    while let Some(script) = pending.pop() {
        for statement in &script.statements {
            pending.extend(statement.child_scripts());
            let Some(parent) = script.retained_source_tokens_for_statement(statement) else {
                continue;
            };
            is_retained |= parent == tokens
                || parent.nested_bindings().iter().any(|(offset, original)| {
                    tokens
                        .words()
                        .first()
                        .is_some_and(|head| head.source().span.start() == *offset)
                        && original == binding
                });
        }
    }
    is_retained.then_some(())?;
    let offset = tokens.words().first()?.source().span.start();
    let original = super::original_native_compiler_words(
        &module.source,
        tokens.words(),
        offset,
        input.lexer_config(),
    )?;
    let scope = positioned.original_logical_summary_scope(input, &original)?;
    // An independently selected source descriptor has no user-procedure edge.
    let named_only = super::source_structure::original_logical_registry_words_for_module(
        module, registry, tokens,
    )
    .is_some_and(|words| {
        matches!(words.source(),
            super::source_structure::OriginalRegistrySource::SourceTransitions(advice)
                if advice.has_named_only_logical_summary_descriptor())
    });
    if named_only {
        return Some(OriginalProcedureMayDependencies {
            bodies: Vec::new(),
            unknown_alternatives: false,
        });
    }
    let head = tcl_syntax::word_rules::original_static_word_unicode_value(original.first()?);
    let candidates = head.as_deref().and_then(|head| {
        tcl_syntax::naming::authored_source_command_candidates(scope.namespace_recipe(), &[], head)
    });
    let cards = positioned.original_logical_procedure_body_cards()?;
    let mut bodies: Vec<_> = module
        .original_source_procedure_bodies()
        .filter_map(|(id, procedure)| {
            let authentic_purpose =
                original_logical_summary_body_purpose_matches(module, id, procedure);
            if !authentic_purpose || !retained.matches_original_procedure_summary(*id, procedure) {
                return None;
            }
            cards
                .iter()
                .any(|card| {
                    card.matches_source(&module.source, input)
                        && procedure.declaration_site.as_ref() == Some(card.site())
                        && procedure.body_offset == card.scope().scope_body().content_span().start()
                        && procedure.params_raw == card.parameters_text()
                        && procedure.params.iter().map(String::as_str).eq(card
                            .parameters()
                            .iter()
                            .map(|parameter| parameter.name.as_str()))
                        && candidates
                            .as_ref()
                            .is_none_or(|candidates| candidates.contains(card.summary_coordinate()))
                })
                .then_some(*id)
        })
        .collect();
    bodies.sort_unstable();
    bodies.dedup();
    Some(OriginalProcedureMayDependencies {
        bodies,
        unknown_alternatives: true,
    })
}

/// Join original call geometry to genuine declaration cards for MAY consumers.
/// Implementation-backed selection keeps its stronger existing owner; Native
/// source cards retain other handler/alias possibilities independently.
#[doc(hidden)]
#[must_use]
pub fn original_procedure_may_dependencies_for_word_for_module(
    tokens: &CommandTokens,
    word: &str,
    module: &Module,
    registry: FactView<'_>,
) -> Option<OriginalProcedureMayDependencies> {
    let binding = tokens.source_binding()?;
    if binding.has_original_native_source_command() {
        if !binding.original_native_source_may_owner(tokens, word, module, registry) {
            return None;
        }
        return Some(OriginalProcedureMayDependencies {
            bodies: module
                .original_source_procedure_bodies()
                .map(|(id, _)| *id)
                .collect(),
            unknown_alternatives: true,
        });
    }
    if let Some(bodies) =
        original_source_procedure_ids_for_word_for_module(tokens, word, module, registry)
    {
        return Some(OriginalProcedureMayDependencies {
            bodies,
            unknown_alternatives: false,
        });
    }
    let metadata = binding.original_invocation_metadata_for_module(tokens, module, registry)?;
    let input = metadata.source_analysis_input()?;
    if input.has_logical_source_name_context()
        || input.has_hosted_source_name_context()
        || module.source_metadata_input.as_ref() != Some(input)
    {
        return None;
    }
    let lookup = binding.original_static_head_lookup_for_tokens(tokens)?;
    if lookup.name_input().bytes() != word.as_bytes()
        || lookup.site().source.source_image() != &module.source
    {
        return None;
    }
    let retained = module.facts.retained_source_bindings.as_ref()?;
    retained.positioned_for_module(module, registry)?;
    let candidates = module
        .facts
        .original_native_declaration_body_units
        .iter()
        .filter_map(|(id, card)| {
            let procedure = module.body_units.get(id)?;
            (module.procedure_ids.owns(*id)
                && card.matches_procedure(module, procedure)
                && retained.matches_original_procedure_summary(*id, procedure))
            .then_some((card.source_slot(), card.original_name_input().policy(), *id))
        });
    let mut bodies = lookup.matching_slot_publications(candidates)?;
    bodies.sort_unstable();
    bodies.dedup();
    Some(OriginalProcedureMayDependencies {
        bodies,
        unknown_alternatives: true,
    })
}
