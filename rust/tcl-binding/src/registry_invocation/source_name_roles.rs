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

//! Original name-role metadata, with execution and source purposes kept separate.

use super::{CommandTokens, InvocationFacts, ResolvedStatementInvocation};
use crate::command_binding::ir_facts::CommandTokensBinding;
use tcl_registry::facts::FactView;

pub struct OriginalVariableNameOperand(String);

impl OriginalVariableNameOperand {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl ResolvedStatementInvocation {
    pub fn original_variable_name_operand(
        &self,
        argument: usize,
    ) -> Option<OriginalVariableNameOperand> {
        self.facts
            .arg_roles
            .iter()
            .any(|&(ordinal, role)| {
                self.facts.argument_offset + usize::from(ordinal) == argument
                    && matches!(
                        role,
                        tcl_registry::ArgRole::VarRead | tcl_registry::ArgRole::VarWrite
                    )
            })
            .then_some(())?;
        self.argument_literal(argument)
            .map(OriginalVariableNameOperand)
    }
}

/// Possible name operands from a complete actual original source owner.
/// This result grants no Normal completion, entered frame or cell identity.
pub struct SourceNameRoleInventory {
    facts: Box<InvocationFacts>,
    values: Vec<Option<String>>,
    unknown_residual: bool,
    roles: Vec<(usize, tcl_registry::ArgRole)>,
    roles_complete: bool,
    direct_written_arguments: bool,
    config: tcl_lexer::LexerConfig,
}
impl SourceNameRoleInventory {
    #[must_use]
    pub fn config(&self) -> tcl_lexer::LexerConfig {
        self.config
    }
    #[must_use]
    pub fn facts(&self) -> &InvocationFacts {
        &self.facts
    }
    #[must_use]
    pub fn argument_literal(&self, argument: usize) -> Option<String> {
        self.values.get(argument)?.clone()
    }
    pub fn original_variable_name_operand(
        &self,
        argument: usize,
    ) -> Option<OriginalVariableNameOperand> {
        self.roles
            .iter()
            .any(|&(ordinal, role)| {
                ordinal == argument
                    && matches!(
                        role,
                        tcl_registry::ArgRole::VarRead | tcl_registry::ArgRole::VarWrite
                    )
            })
            .then_some(())?;
        self.argument_literal(argument)
            .map(OriginalVariableNameOperand)
    }
    #[must_use]
    pub fn roles(&self) -> &[(usize, tcl_registry::ArgRole)] {
        &self.roles
    }
    #[must_use]
    pub fn roles_complete(&self) -> bool {
        self.roles_complete
    }
    #[must_use]
    pub fn direct_written_arguments(&self) -> bool {
        self.direct_written_arguments
    }
    #[must_use]
    pub fn has_unknown_residual(&self) -> bool {
        self.unknown_residual
    }

    fn from_selected(
        invocation: ResolvedStatementInvocation,
        unknown_residual: bool,
        config: tcl_lexer::LexerConfig,
    ) -> Self {
        let direct_written_arguments = invocation.effective.origins.len()
            == invocation.effective.words.len()
            && invocation.effective.origins.len() == invocation.arguments.len().saturating_add(1)
            && invocation
                .effective
                .origins
                .iter()
                .enumerate()
                .skip(1)
                .all(|(index, origin)| *origin == super::InvocationWordOrigin::Written(index));
        let values = (0..invocation.arguments.len())
            .map(|argument| invocation.argument_literal(argument))
            .collect();
        let roles = invocation
            .facts
            .arg_roles
            .iter()
            .map(|&(ordinal, role)| {
                (
                    invocation.facts.argument_offset + usize::from(ordinal),
                    role,
                )
            })
            .collect();
        let roles_complete = invocation.facts.arg_roles_complete;
        Self {
            facts: invocation.facts,
            values,
            unknown_residual: unknown_residual || !roles_complete,
            roles,
            roles_complete,
            direct_written_arguments,
            config,
        }
    }
}

/// Explicit Standalone syntax inventory under the caller's actual grammar.
/// These literal values supply possible names, never point or handler ownership.
pub fn standalone_written_source_name_roles(
    registry: FactView<'_>,
    words: &[tcl_lexer::NativeWord],
    dialect: Option<tcl_native_model::InvocationDialect>,
) -> Option<SourceNameRoleInventory> {
    let first = words.first()?;
    let config = first.config();
    if words
        .iter()
        .any(|word| word.image() != first.image() || word.config() != config || word.group().expand)
    {
        return None;
    }
    let plan = tcl_lexer::native_script_words_in_with_purpose(
        first.image().clone(),
        tcl_lexer::Span::new(first.word_span().start(), words.last()?.word_span().end()),
        config,
        tcl_lexer::SourceSegmentationPurpose::NestedScript,
    )
    .ok()?;
    let [command] = plan.commands.as_slice() else {
        return None;
    };
    if plan.fatal_tail.is_some() || command.words != words {
        return None;
    }
    let values: Vec<Option<String>> = words
        .iter()
        .map(|word| {
            String::from_utf8(tcl_syntax::word_rules::original_static_word_unicode_value(
                word,
            )?)
            .ok()
        })
        .collect();
    let head = values.first()?.as_deref()?;
    if head.contains('\0') {
        return None;
    }
    let arguments: Vec<_> = values
        .iter()
        .skip(1)
        .map(|value| {
            value.as_deref().map_or(
                tcl_registry::InvocationWord::Dynamic,
                tcl_registry::InvocationWord::Literal,
            )
        })
        .collect();
    let invocation = registry
        .resolve_structured_invocation(
            tcl_registry::InvocationWords::structured(
                tcl_registry::InvocationWord::Literal(head),
                &arguments,
            ),
            dialect.and_then(tcl_native_model::InvocationDialect::authoring_query),
        )
        .resolved()?;
    let facts = Box::new(invocation.facts());
    let (roles, roles_complete) = invocation.authored_source_argument_roles();
    let roles = roles
        .into_iter()
        .map(|(ordinal, role)| (facts.argument_offset + usize::from(ordinal), role))
        .collect();
    Some(SourceNameRoleInventory {
        facts,
        values: values.into_iter().skip(1).collect(),
        roles,
        roles_complete,
        direct_written_arguments: true,
        config,
        unknown_residual: !roles_complete,
    })
}

/// Literal receiver names under the actual selected argument role. A list
/// role parses the decoded word value; a scalar role preserves that whole value.
pub fn original_name_role_values(
    registry: FactView<'_>,
    tokens: &CommandTokens,
    argument: usize,
    role: tcl_registry::ArgRole,
) -> Option<Vec<String>> {
    let source = original_source_name_roles(registry, tokens)?;
    (source.roles_complete()
        && source.direct_written_arguments()
        && source.roles().contains(&(argument, role)))
    .then_some(())?;
    let value = source.argument_literal(argument)?;
    match role {
        tcl_registry::ArgRole::VarWrite => Some(vec![value]),
        tcl_registry::ArgRole::LoopVarList => Some(
            tcl_syntax::word_rules::WordValueRules::from_config(&source.config())
                .split_list(&value)
                .ok()?
                .into_iter()
                .map(std::borrow::Cow::into_owned)
                .collect(),
        ),
        _ => None,
    }
}

fn trace_owned_role<T>(stage: &'static str, value: Option<T>) -> Option<T> {
    static LOGS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    if value.is_none()
        && tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_VAR_ESCAPE_BODY_OWNERS").is_some()
        && LOGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 64
    {
        eprintln!("NATIVE_READONLY_FACT stage={stage} present=false");
    }
    value
}
#[must_use]
pub fn original_assignment_name_operand(
    registry: FactView<'_>,
    tokens: &CommandTokens,
    statement_name: &str,
) -> Option<(OriginalVariableNameOperand, bool)> {
    let _probe =
        crate::command_binding::SourceInvocationBinding::begin_original_readonly_metadata_probe();

    let source = trace_owned_role(
        "assignment.source_roles",
        original_source_name_roles(registry, tokens),
    )?;
    trace_owned_role(
        "assignment.name_trait",
        source
            .facts
            .traits
            .contains(tcl_registry::Traits::FIRST_ARG_VARNAME)
            .then_some(()),
    )?;
    let argument = source.facts.argument_offset;
    trace_owned_role(
        "assignment.write_role",
        source
            .roles
            .contains(&(argument, tcl_registry::ArgRole::VarWrite))
            .then_some(()),
    )?;
    let name = trace_owned_role(
        "assignment.literal_name",
        source.original_variable_name_operand(argument),
    )?;
    trace_owned_role(
        "assignment.ir_name_match",
        (name.as_str() == statement_name).then_some((name, source.has_unknown_residual())),
    )
}

/// Conditional source metadata under the actual supplied input. Existing
/// declaration/body/compiler purposes keep terminal ownership of their route.
/// Only an independently authenticated unresolved point can select the separate
/// written-vocabulary view, retaining an unknown residual in every case.
/// No runtime target, namespace, value, frame or executable fact follows.
#[must_use]
pub fn original_source_metadata_name_roles(
    registry: FactView<'_>,
    tokens: &CommandTokens,
    input: &tcl_model::input::ResolvedAnalysisInput,
) -> Option<SourceNameRoleInventory> {
    if tokens.synthetic.is_some() || !tokens.original_words_match_argv_text() {
        return None;
    }
    let binding = tokens.source_binding()?;
    binding.original_invocation_metadata_for_input(tokens, input, registry)?;
    if input.has_logical_source_name_context()
        || input.has_hosted_source_name_context()
        || binding.has_nonpoint_original_source_name_role_owner()
        || !binding.execution_is_unknown()
        || binding.execution_targets().next().is_some()
        || binding.proved_handler_target().is_some()
    {
        return original_source_name_roles(registry, tokens);
    }
    unresolved_point_source_name_roles(registry, tokens, input)
}

fn unresolved_point_source_name_roles(
    registry: FactView<'_>,
    tokens: &CommandTokens,
    input: &tcl_model::input::ResolvedAnalysisInput,
) -> Option<SourceNameRoleInventory> {
    let binding = tokens.source_binding()?;
    binding.original_invocation_metadata_for_input(tokens, input, registry)?;
    let site = binding.invocation_site()?;
    let words = super::original_native_compiler_words(
        site.source.source_image(),
        tokens.words(),
        site.offset,
        binding.original_lexer_config_for_tokens(tokens)?,
    )?;
    source_name_roles_from_point_words(registry, tokens, input, &words)
}

fn source_name_roles_from_point_words(
    registry: FactView<'_>,
    tokens: &CommandTokens,
    input: &tcl_model::input::ResolvedAnalysisInput,
    words: &[tcl_lexer::NativeWord],
) -> Option<SourceNameRoleInventory> {
    let binding = tokens.source_binding()?;
    let metadata = binding.original_invocation_metadata_for_input(tokens, input, registry)?;
    let retained_input = metadata.source_analysis_input()?;
    let config = binding.original_lexer_config_for_tokens(tokens)?;
    if retained_input.lexer_config() != config {
        return None;
    }
    let realm = binding.original_source_realm_for_input(tokens, input, registry)?;
    let site = binding.invocation_site()?;
    let (command, recorded) = binding.original_recorded_command()?;
    if recorded.words() != tokens.words() || command.argv.first()?.span.start() != site.offset {
        return None;
    }
    let original = super::original_native_compiler_words(
        site.source.source_image(),
        tokens.words(),
        site.offset,
        config,
    )?;
    if original.as_slice() != words {
        return None;
    }
    let values = words
        .iter()
        .map(|word| {
            String::from_utf8(tcl_syntax::word_rules::original_static_word_unicode_value(
                word,
            )?)
            .ok()
        })
        .collect::<Vec<_>>();
    if values.iter().flatten().any(|value| value.contains('\0')) {
        return None;
    }
    let head = values.first()?.as_deref()?;
    let arguments = words
        .iter()
        .zip(&values)
        .skip(1)
        .map(|(word, value)| {
            if word.group().expand {
                tcl_registry::InvocationWord::Expanded
            } else {
                value.as_deref().map_or(
                    tcl_registry::InvocationWord::Dynamic,
                    tcl_registry::InvocationWord::Literal,
                )
            }
        })
        .collect::<Vec<_>>();
    let mut dialect =
        tcl_native_model::InvocationDialect::of_profile(retained_input.unit_profile());
    dialect.lexer_grammar = config.grammar_over(dialect.lexer_grammar);
    dialect.word_values = tcl_syntax::word_rules::WordValueRules::from_config(&config);
    let context = retained_input.borrowed_context_registry();
    let schema = tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
        registry,
        Some(context.context()),
        tcl_registry::InvocationWords::structured(
            tcl_registry::InvocationWord::Literal(head),
            &arguments,
        )
        .with_dialect(dialect),
        realm,
    )
    .resolved()?;
    let facts = Box::new(schema.facts());
    let (roles, roles_complete) = schema.authored_source_argument_roles();
    let roles = roles
        .into_iter()
        .map(|(argument, role)| (facts.argument_offset + usize::from(argument), role))
        .collect();
    Some(SourceNameRoleInventory {
        facts,
        values: values.into_iter().skip(1).collect(),
        unknown_residual: true,
        roles,
        roles_complete,
        direct_written_arguments: !words.iter().any(|word| word.group().expand),
        config,
    })
}

fn probe_role<T>(stage: &'static str, value: Option<T>) -> Option<T> {
    crate::command_binding::SourceInvocationBinding::probe_original_readonly_option(stage, value)
}

fn probe_role_guard(stage: &'static str, failed: bool) -> bool {
    if failed {
        let _ = probe_role::<()>(stage, None);
    }
    failed
}

fn source_roles_without_layout(
    binding: &crate::command_binding::SourceInvocationBinding,
    tokens: &CommandTokens,
    registry: FactView<'_>,
) -> Option<SourceNameRoleInventory> {
    if binding.has_original_logical_source_name_role_owner() {
        let input = probe_role(
            "roles.logical_input",
            binding.original_logical_source_input_for_name_roles(tokens, registry),
        )?;
        let words = probe_role(
            "roles.logical_words",
            binding.original_logical_source_words(tokens, input, registry),
        )?;
        return from_source_words(&words, input);
    }
    if binding.has_original_authored_source_body_name_role_owner() {
        let scope = binding.original_authored_source_body_scope_for_name_roles(tokens, registry)?;
        return from_authored_body_scope(scope, tokens, registry);
    }
    let input = probe_role(
        "roles.native_input",
        binding.original_native_source_input_for_name_roles(tokens, registry),
    )?;
    let words = probe_role(
        "roles.native_words",
        binding.original_native_source_words(tokens, input, registry),
    )?;
    probe_role("roles.native_inventory", from_source_words(&words, input))
}

#[must_use]
pub fn original_source_name_roles(
    registry: FactView<'_>,
    tokens: &CommandTokens,
) -> Option<SourceNameRoleInventory> {
    if probe_role_guard("roles.unsynthetic", tokens.synthetic.is_some())
        || probe_role_guard(
            "roles.original_argv",
            !tokens.original_words_match_argv_text(),
        )
    {
        return None;
    }
    let Some(binding) = tokens.source_binding() else {
        return probe_role("roles.binding", None);
    };
    if binding.has_original_authored_source_body_name_role_owner()
        && let Some(scalar) = super::original_authored_scalar_invocation(tokens, registry)
    {
        let roles = scalar.written_roles();
        let facts = scalar.with_source_schema(registry, |schema| Some(Box::new(schema.facts())))?;
        let values = (0..tokens.words().len().checked_sub(1)?)
            .map(|argument| scalar.argument_literal(argument))
            .collect();
        return Some(SourceNameRoleInventory {
            facts,
            values,
            unknown_residual: true,
            roles,
            roles_complete: true,
            direct_written_arguments: true,
            config: binding
                .original_authored_scalar_body_scope(tokens, registry)?
                .config(),
        });
    }
    if !binding.has_original_source_layout_owner() {
        return source_roles_without_layout(binding, tokens, registry);
    }
    let metadata = probe_role(
        "roles.metadata",
        binding
            .original_source_metadata_for_advice(tokens, registry)
            .ok(),
    )?;
    if let Some(invocation) =
        super::resolved_tokens_invocation_with_metadata_context(registry, metadata, tokens).or_else(
            || super::resolved_handler_invocation_with_metadata_context(registry, metadata, tokens),
        )
    {
        if let Some(context) = metadata {
            let input = context.source_analysis_input()?;
            let realm = binding.original_source_realm_for_input(tokens, input, registry)?;
            invocation.with_metadata_schema(registry, context, realm, |schema| {
                (schema.facts() == *invocation.facts).then_some(())
            })?;
        }
        return Some(SourceNameRoleInventory::from_selected(
            invocation,
            false,
            binding.original_lexer_config_for_tokens(tokens)?,
        ));
    }
    if let Some(context) = metadata {
        let input = context.source_analysis_input()?;
        if !input.has_logical_source_name_context() && !input.has_hosted_source_name_context() {
            // A present child owner keeps its own terminal source obligations.
            // Root compiler syntax has a distinct source-only metadata purpose.
            if binding.has_original_native_source_command() {
                let words = binding.original_native_source_words(tokens, input, registry)?;
                return from_source_words(&words, input);
            }
            let words = binding
                .original_compiler_point_words_for_source_metadata(tokens, input, registry)?;
            return source_name_roles_from_point_words(registry, tokens, input, &words);
        }
        let invocation = super::original_logical_operation_invocation_with_metadata_context(
            registry, context, tokens,
        )?;
        let advice = binding.original_conditional_operand_layout_advice(tokens, registry)?;
        return Some(SourceNameRoleInventory::from_selected(
            invocation,
            !advice.closed_logical_source_lookup(),
            binding.original_lexer_config_for_tokens(tokens)?,
        ));
    }
    let source = super::original_authored_source_structure(tokens, registry)?;
    let count = source.facts().frozen_argument_count?;
    Some(SourceNameRoleInventory {
        facts: Box::new(source.facts().clone()),
        values: (0..count)
            .map(|argument| source.argument_literal(argument))
            .collect(),
        unknown_residual: source.has_unknown_residual() || !source.facts().arg_roles_complete,
        roles: source
            .facts()
            .arg_roles
            .iter()
            .map(|&(ordinal, role)| (source.facts().argument_offset + usize::from(ordinal), role))
            .collect(),
        roles_complete: source.facts().arg_roles_complete,
        direct_written_arguments: source.direct_written_arguments(),
        config: source.config(),
    })
}

pub(crate) fn original_authored_substitution_name_roles(
    receipt: &crate::word_subst::OriginalAuthoredSourceSubstitutionWords,
    registry: FactView<'_>,
) -> Option<SourceNameRoleInventory> {
    receipt.with_source_schema(registry, |schema| {
        let facts = Box::new(schema.facts());
        let (roles, roles_complete) = schema.authored_source_argument_roles();
        let roles = roles
            .into_iter()
            .map(|(ordinal, role)| (facts.argument_offset + usize::from(ordinal), role))
            .collect();
        let words = receipt.original_words();
        let values = words
            .iter()
            .skip(1)
            .map(|word| {
                String::from_utf8(tcl_syntax::word_rules::original_static_word_unicode_value(
                    word,
                )?)
                .ok()
            })
            .collect();
        Some(SourceNameRoleInventory {
            facts,
            values,
            roles,
            roles_complete,
            direct_written_arguments: true,
            config: words.first()?.config(),
            unknown_residual: true,
        })
    })
}

fn from_authored_body_scope(
    scope: &super::OriginalAuthoredSourceBodyScope,
    tokens: &CommandTokens,
    registry: FactView<'_>,
) -> Option<SourceNameRoleInventory> {
    let original = scope.original_words(tokens, registry)?;
    scope.with_source_schema(tokens, registry, |schema| {
        let facts = Box::new(schema.facts());
        let (roles, roles_complete) = schema.authored_source_argument_roles();
        let roles = roles
            .into_iter()
            .map(|(ordinal, role)| (facts.argument_offset + usize::from(ordinal), role))
            .collect();
        let values = original
            .iter()
            .skip(1)
            .map(|word| {
                String::from_utf8(tcl_syntax::word_rules::original_static_word_unicode_value(
                    word,
                )?)
                .ok()
            })
            .collect();
        Some(SourceNameRoleInventory {
            facts,
            values,
            roles,
            roles_complete,
            direct_written_arguments: true,
            config: scope.config(),
            unknown_residual: true,
        })
    })
}

fn from_source_words(
    words: &super::source_structure::OriginalRegistryWords,
    input: &tcl_model::input::ResolvedAnalysisInput,
) -> Option<SourceNameRoleInventory> {
    let (facts, (roles, roles_complete)) =
        words.with_source_schema(input.borrowed_context_registry(), |schema| {
            let roles = if input.has_logical_source_name_context() {
                schema.authored_logical_source_argument_roles()
            } else {
                schema.authored_source_argument_roles()
            };
            let facts = schema.facts();
            let (roles, complete) = roles;
            let roles = roles
                .into_iter()
                .map(|(argument, role)| (facts.argument_offset + usize::from(argument), role))
                .collect();
            (Box::new(facts), (roles, complete))
        })?;
    let unknown_residual = !roles_complete
        || match words.source() {
            super::source_structure::OriginalRegistrySource::SourceTransitions(advice) => {
                !advice.obligations().is_empty() || !advice.uncertain_operations().is_empty()
            }
            _ => true,
        };
    let values = words
        .arguments()
        .iter()
        .map(|word| {
            std::str::from_utf8(word.literal_bytes()?)
                .ok()
                .map(str::to_owned)
        })
        .collect();
    Some(SourceNameRoleInventory {
        facts,
        values,
        unknown_residual,
        roles,
        roles_complete,
        direct_written_arguments: words.origins().len()
            == words.arguments().len().saturating_add(1)
            && words
                .origins()
                .iter()
                .enumerate()
                .skip(1)
                .all(|(index, origin)| *origin == super::InvocationWordOrigin::Written(index)),
        config: input.lexer_config(),
    })
}
