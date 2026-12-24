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

//! Source control-flow grammar keeps hosted metadata separate from handlers.

use super::source_structure::OriginalRegistryWords;
use super::{CommandTokens, InvocationMetadataContext, LogicalStructuredInvocation};
use crate::command_binding::ir_facts::CommandTokensBinding;
use tcl_registry::facts::FactView;

macro_rules! n17_source_trace {
    ($($arg:tt)*) => {
        if cfg!(debug_assertions)
            && tcl_dialect::trace_env::var("TCL_LSP_TRACE_N17_FOLD").as_deref() == Ok("first-gate-v1")
        {
            eprintln!("N17_SOURCE {}", format_args!($($arg)*));
        }
    };
}

pub enum SourceStructuredInvocation {
    Logical(Box<LogicalStructuredInvocation>),
    Hosted(Box<HostedStructuredInvocation>),
    NativeSource(Box<HostedStructuredInvocation>),
    LogicalSource(Box<HostedStructuredInvocation>),
    Authored(Box<super::authored_controls::AuthoredSourceInvocation>),
}

pub struct HostedStructuredInvocation {
    words: OriginalRegistryWords,
    input: tcl_model::input::ResolvedAnalysisInput,
    descriptor: tcl_registry::CanonicalCommandDescriptorKey<'static>,
    hook: tcl_registry::hooks::LoweringHookId,
    source_roles: Vec<(usize, tcl_registry::ArgRole)>,
    case_bodies: Option<tcl_registry::case_bodies::CaseBodyOperands>,
}

struct SourceBodyLayout {
    roles: Vec<(usize, tcl_registry::ArgRole)>,
    case_bodies: Option<tcl_registry::case_bodies::CaseBodyOperands>,
}

fn source_body_layout(
    words: &OriginalRegistryWords,
    input: &tcl_model::input::ResolvedAnalysisInput,
    schema: &tcl_registry::ResolvedInvocation<'_, '_>,
) -> Option<SourceBodyLayout> {
    let case_bodies = if schema.semantics.options.case_list.is_some() {
        (schema.semantics.frame_effect.is_none()
            && schema.semantics.body_kind == tcl_registry::BodyKind::Plain
            && schema.semantics.body_interpreter == tcl_registry::BodyInterpreter::Current)
            .then_some(())?;
        let clauses = schema.authored_source_case_clause_projection(
            tcl_syntax::word_rules::WordValueRules::from_config(&input.lexer_config()),
        )?;
        // An operand count the subject's value decides leaves the timing open;
        // the command's own body trait still answers it.
        let counted = schema.facts().arity_accepts_frozen_arguments().is_some();
        for body in &clauses.bodies {
            let runs_now = schema
                .authored_source_script_timing_at(body.argument)
                .map_or_else(
                    || {
                        !counted
                            && !schema
                                .semantics
                                .traits
                                .contains(tcl_registry::Traits::DEFERS_BODY)
                    },
                    |timing| timing == tcl_registry::ScriptTiming::SameInvocation,
                );
            if !runs_now {
                return None;
            }
        }
        Some(clauses)
    } else {
        None
    };
    let source_roles = if let Some(clauses) = &case_bodies {
        let mut roles = Vec::new();
        for body in &clauses.bodies {
            if !roles.contains(&(body.argument, tcl_registry::ArgRole::Body)) {
                roles.push((body.argument, tcl_registry::ArgRole::Body));
            }
        }
        roles
    } else {
        schema.authored_source_argument_roles().1.then_some(())?;
        words.roles()?.to_vec()
    };
    for &(argument, role) in &source_roles {
        if role == tcl_registry::ArgRole::Body
            && words.arguments().get(argument)?.literal_bytes().is_none()
        {
            return None;
        }
    }
    Some(SourceBodyLayout {
        roles: source_roles,
        case_bodies,
    })
}

#[must_use]
pub fn original_hosted_structured_invocation(
    registry: FactView<'_>,
    context: InvocationMetadataContext<'_>,
    tokens: &CommandTokens,
) -> Option<SourceStructuredInvocation> {
    let input = context.source_analysis_input()?;
    let metadata =
        super::source_taint::original_hosted_source_registry_metadata(registry, context, tokens)?;
    if metadata
        .shape()
        .original_words()
        .iter()
        .any(|word| word.group().expand)
    {
        return None;
    }
    let words = super::source_structure::original_vendor_registry_words(
        input.borrowed_context_registry(),
        tokens,
        metadata,
    )?;
    let (descriptor, hook, source_roles, case_bodies) =
        words.with_source_schema(input.borrowed_context_registry(), |schema| {
            let hook = schema.facts().lowering_hook?;
            if !matches!(
                hook,
                tcl_registry::hooks::LoweringHookId::If
                    | tcl_registry::hooks::LoweringHookId::Switch
                    | tcl_registry::hooks::LoweringHookId::While
                    | tcl_registry::hooks::LoweringHookId::For
                    | tcl_registry::hooks::LoweringHookId::Foreach
                    | tcl_registry::hooks::LoweringHookId::Catch
                    | tcl_registry::hooks::LoweringHookId::Set
            ) {
                return None;
            }
            // `switch $subject {list}` counts its operands only when the
            // subject is no option, which its value decides. Reading it as an
            // option leaves too few words and raises before any arm runs.
            if schema.facts().arity_accepts_frozen_arguments() == Some(false) {
                return None;
            }
            // A handler's scalar store lowers only for a frame-local literal
            // name; a qualified one (`static::`, `::`) stays the hosted call
            // its namespace and event checks read.
            if hook == tcl_registry::hooks::LoweringHookId::Set
                && !words
                    .arguments()
                    .first()
                    .and_then(|word| word.literal_bytes())
                    .is_some_and(
                        tcl_syntax::naming::source_variable_name_is_frame_local_for_all_policies,
                    )
            {
                return None;
            }
            let SourceBodyLayout { roles, case_bodies } =
                source_body_layout(&words, input, schema)?;
            Some((schema.descriptor_key(), hook, roles, case_bodies))
        })??;
    Some(SourceStructuredInvocation::Hosted(Box::new(
        HostedStructuredInvocation {
            words,
            input: input.clone(),
            descriptor,
            hook,
            source_roles,
            case_bodies,
        },
    )))
}

/// Registry facts of a hosted handler's literal scalar store, selected from
/// the hosted source metadata alone. Advice only: no handler target, native
/// dispatch or completion is issued.
pub(crate) fn original_hosted_scalar_store_facts(
    registry: FactView<'_>,
    context: InvocationMetadataContext<'_>,
    tokens: &CommandTokens,
) -> Option<tcl_registry::InvocationFacts> {
    let input = context.source_analysis_input()?;
    let metadata =
        super::source_taint::original_hosted_source_registry_metadata(registry, context, tokens)?;
    if metadata
        .shape()
        .original_words()
        .iter()
        .any(|word| word.group().expand)
    {
        return None;
    }
    let words = super::source_structure::original_vendor_registry_words(
        input.borrowed_context_registry(),
        tokens,
        metadata,
    )?;
    words
        .with_source_schema(input.borrowed_context_registry(), |schema| {
            let facts = schema.facts();
            (facts.lowering_hook == Some(tcl_registry::hooks::LoweringHookId::Set)).then_some(facts)
        })
        .flatten()
}

#[must_use]
pub fn original_native_source_structured_invocation(
    registry: FactView<'_>,
    context: InvocationMetadataContext<'_>,
    tokens: &CommandTokens,
) -> Option<SourceStructuredInvocation> {
    n17_source_trace!(
        "native-structure entry span={:?}",
        tokens.words().first().map(|word| word.source().span)
    );
    let input = context.source_analysis_input().or_else(|| {
        n17_source_trace!("decline=native-structure-input");
        None
    })?;
    if input.has_logical_source_name_context()
        || input.has_hosted_source_name_context()
        || !context.matches_registry(registry)
    {
        n17_source_trace!("decline=native-structure-context");
        return None;
    }
    let words = tokens
        .source_binding()
        .or_else(|| {
            n17_source_trace!("decline=native-structure-binding");
            None
        })?
        .original_native_source_words(tokens, input, registry)
        .or_else(|| {
            n17_source_trace!("decline=native-structure-words");
            None
        })?;
    if !matches!(
        words.source(),
        super::source_structure::OriginalRegistrySource::SourceTransitions(_)
    ) || tokens
        .words()
        .iter()
        .any(|word| matches!(word, tcl_source::words::WordExpr::Expand { .. }))
    {
        n17_source_trace!("decline=native-structure-purpose-or-expansion");
        return None;
    }
    if words
        .origins()
        .iter()
        .enumerate()
        .any(|(written, origin)| *origin != super::InvocationWordOrigin::Written(written))
    {
        n17_source_trace!("decline=native-structure-origin");
        return None;
    }
    let (descriptor, hook, source_roles, case_bodies) = words
        .with_source_schema(input.borrowed_context_registry(), |schema| {
            use tcl_registry::hooks::LoweringHookId;
            let hook = schema.facts().lowering_hook.or_else(|| {
                n17_source_trace!("decline=native-structure-hook");
                None
            })?;
            if !matches!(
                hook,
                LoweringHookId::Set
                    | LoweringHookId::Return
                    | LoweringHookId::Expr
                    | LoweringHookId::If
                    | LoweringHookId::Switch
                    | LoweringHookId::While
                    | LoweringHookId::For
                    | LoweringHookId::Foreach
                    | LoweringHookId::Lmap
                    | LoweringHookId::Catch
                    | LoweringHookId::Try
            ) || schema.facts().arity_accepts_frozen_arguments() != Some(true)
            {
                n17_source_trace!("decline=native-structure-hook-or-arity hook={hook:?}");
                return None;
            }
            let SourceBodyLayout { roles, case_bodies } = source_body_layout(&words, input, schema)
                .or_else(|| {
                    n17_source_trace!("decline=native-structure-body-layout hook={hook:?}");
                    None
                })?;
            Some((schema.descriptor_key(), hook, roles, case_bodies))
        })
        .or_else(|| {
            n17_source_trace!("decline=native-structure-schema");
            None
        })??;
    n17_source_trace!("native-structure accepted hook={hook:?}");
    Some(SourceStructuredInvocation::NativeSource(Box::new(
        HostedStructuredInvocation {
            words,
            input: input.clone(),
            descriptor,
            hook,
            source_roles,
            case_bodies,
        },
    )))
}

/// Conditional control grammar from the held Logical body and original argv.
/// Stronger source layouts retain their own terminal readers. Literal argv
/// excludes lookup changes during substitution; prior uncertainty still refuses.
#[must_use]
pub fn original_logical_source_structured_invocation(
    registry: FactView<'_>,
    context: InvocationMetadataContext<'_>,
    tokens: &CommandTokens,
) -> Option<SourceStructuredInvocation> {
    let input = context.source_analysis_input()?;
    if !input.has_logical_source_name_context() || !context.matches_registry(registry) {
        return None;
    }
    let words = tokens
        .source_binding()?
        .original_logical_source_words(tokens, input, registry)?;
    let super::source_structure::OriginalRegistrySource::SourceTransitions(advice) = words.source()
    else {
        return None;
    };
    if advice.logical_source_scope().is_none()
        || !advice.lineage().is_empty()
        || !advice.uncertain_operations().is_empty()
        || advice.obligations().contains(
            &crate::command_binding::SourceCommandTransitionObligation::UnknownEarlierMutation,
        )
        || advice.original_words().iter().any(|word| {
            word.group().expand
                || tcl_syntax::word_rules::original_static_word_unicode_value(word).is_none()
        })
        || words.origins().len() != tokens.words().len()
        || words
            .origins()
            .iter()
            .enumerate()
            .any(|(written, origin)| *origin != super::InvocationWordOrigin::Written(written))
    {
        return None;
    }
    let (descriptor, hook, source_roles) =
        words.with_source_schema(input.borrowed_context_registry(), |schema| {
            use tcl_registry::hooks::LoweringHookId;
            let hook = schema.facts().lowering_hook?;
            if !matches!(
                hook,
                LoweringHookId::If
                    | LoweringHookId::While
                    | LoweringHookId::For
                    | LoweringHookId::Foreach
                    | LoweringHookId::Lmap
                    | LoweringHookId::Catch
                    | LoweringHookId::Try
            ) || schema.facts().arity_accepts_frozen_arguments() != Some(true)
                || schema.semantics.frame_effect.is_some()
                || schema.semantics.body_kind != tcl_registry::BodyKind::Plain
                || schema.semantics.body_interpreter != tcl_registry::BodyInterpreter::Current
            {
                return None;
            }
            let projection = schema.authored_logical_source_role_projection()?;
            if projection.selection_unknown() {
                return None;
            }
            let source_roles = projection.argument_roles().to_vec();
            for &(argument, role) in &source_roles {
                if role == tcl_registry::ArgRole::Body
                    && (words.arguments().get(argument)?.literal_bytes().is_none()
                        || schema.authored_source_script_timing_at(argument)?
                            != tcl_registry::ScriptTiming::SameInvocation)
                {
                    return None;
                }
            }
            Some((schema.descriptor_key(), hook, source_roles))
        })??;
    Some(SourceStructuredInvocation::LogicalSource(Box::new(
        HostedStructuredInvocation {
            words,
            input: input.clone(),
            descriptor,
            hook,
            source_roles,
            case_bodies: None,
        },
    )))
}

impl SourceStructuredInvocation {
    #[must_use]
    pub fn canonical_command(&self) -> &str {
        match self {
            Self::Logical(selected) => selected.canonical_command(),
            Self::Authored(selected) => selected.canonical_command(),
            Self::Hosted(selected)
            | Self::NativeSource(selected)
            | Self::LogicalSource(selected) => selected.descriptor.label(),
        }
    }
    #[must_use]
    pub fn descriptor_key(&self) -> tcl_registry::CanonicalCommandDescriptorKey<'_> {
        match self {
            Self::Logical(selected) => selected.descriptor_key(),
            Self::Authored(selected) => selected.descriptor_key(),
            Self::Hosted(selected)
            | Self::NativeSource(selected)
            | Self::LogicalSource(selected) => selected.descriptor,
        }
    }
    #[must_use]
    pub fn lowering_identity(&self) -> super::SelectedLoweringBindingIdentity<'_> {
        match self {
            Self::Logical(selected) => {
                if selected.is_authored_simulation() {
                    super::SelectedLoweringBindingIdentity::AuthoredSimulationSourceSchema(
                        self.descriptor_key(),
                    )
                } else {
                    super::SelectedLoweringBindingIdentity::Logical(self.descriptor_key())
                }
            }
            Self::Authored(_) => {
                super::SelectedLoweringBindingIdentity::AuthoredSourceSchema(self.descriptor_key())
            }
            Self::Hosted(_) => {
                super::SelectedLoweringBindingIdentity::HostedSchema(self.descriptor_key())
            }
            Self::NativeSource(_) => {
                super::SelectedLoweringBindingIdentity::NativeSourceSchema(self.descriptor_key())
            }
            Self::LogicalSource(_) => {
                super::SelectedLoweringBindingIdentity::LogicalSourceSchema(self.descriptor_key())
            }
        }
    }
    pub fn with_metadata_schema<T>(
        &self,
        registry: FactView<'_>,
        context: InvocationMetadataContext<'_>,
        realm: tcl_dialect::model::InvocationRealm,
        apply: impl FnOnce(&tcl_registry::ResolvedInvocation<'_, '_>) -> Option<T>,
    ) -> Option<T> {
        match self {
            Self::Authored(_) => None,
            Self::Logical(selected) => {
                selected.with_metadata_schema(registry, context, realm, apply)
            }
            Self::Hosted(selected)
            | Self::NativeSource(selected)
            | Self::LogicalSource(selected) => {
                if (matches!(self, Self::Hosted(_))
                    && realm != tcl_dialect::model::InvocationRealm::RuleLoader)
                    || !context.matches_registry(registry)
                    || context.source_analysis_input() != Some(&selected.input)
                {
                    return None;
                }
                selected
                    .words
                    .with_source_schema(selected.input.borrowed_context_registry(), apply)?
            }
        }
    }
    /// Source grammar retains its catalogue purpose independently of the
    /// original runtime realm. Full input and store correspondence stay mandatory.
    pub(crate) fn with_original_source_schema<T>(
        &self,
        registry: FactView<'_>,
        context: InvocationMetadataContext<'_>,
        original_realm: tcl_dialect::model::InvocationRealm,
        apply: impl FnOnce(&tcl_registry::ResolvedInvocation<'_, '_>) -> Option<T>,
    ) -> Option<T> {
        if let Self::Authored(selected) = self {
            return selected.with_source_schema(registry, apply);
        }
        let realm = match self {
            Self::Hosted(_) => tcl_dialect::model::InvocationRealm::RuleLoader,
            Self::Logical(_)
            | Self::NativeSource(_)
            | Self::LogicalSource(_)
            | Self::Authored(_) => original_realm,
        };
        self.with_metadata_schema(registry, context, realm, apply)
    }

    /// Independently owned Authored source grammar needs no external context.
    /// Other purposes retain their existing complete supplied metadata checks.
    pub fn with_lowering_source_schema<T>(
        &self,
        registry: FactView<'_>,
        context: Option<InvocationMetadataContext<'_>>,
        realm: tcl_dialect::model::InvocationRealm,
        apply: impl FnOnce(&tcl_registry::ResolvedInvocation<'_, '_>) -> Option<T>,
    ) -> Option<T> {
        if let Self::Authored(selected) = self {
            return selected.with_source_schema(registry, apply);
        }
        self.with_original_source_schema(registry, context?, realm, apply)
    }

    #[must_use]
    pub fn lowering_hook(&self) -> Option<tcl_registry::hooks::LoweringHookId> {
        match self {
            Self::Logical(selected) => selected.lowering_hook(),
            Self::Authored(selected) => selected.lowering_hook(),
            Self::Hosted(selected)
            | Self::NativeSource(selected)
            | Self::LogicalSource(selected) => Some(selected.hook),
        }
    }
    /// Original whole written argument for an effective source operand.
    #[must_use]
    pub fn written_argument(&self, effective: usize) -> Option<usize> {
        match self {
            Self::Logical(selected) => selected.written_argument(effective),
            Self::Hosted(selected)
            | Self::NativeSource(selected)
            | Self::LogicalSource(selected) => {
                match selected.words.origins().get(effective.checked_add(1)?)? {
                    super::InvocationWordOrigin::Written(written) => written.checked_sub(1),
                    _ => None,
                }
            }
            Self::Authored(_) => None,
        }
    }

    #[must_use]
    pub fn written_roles(&self) -> Vec<(usize, tcl_registry::ArgRole)> {
        match self {
            Self::Logical(selected) => selected.written_roles(),
            Self::Authored(selected) => selected.written_roles(),
            Self::Hosted(selected)
            | Self::NativeSource(selected)
            | Self::LogicalSource(selected) => {
                let roles = selected.case_bodies.as_ref().map_or_else(
                    || selected.source_roles.clone(),
                    |clauses| {
                        clauses
                            .bodies
                            .iter()
                            .map(|body| (body.argument, tcl_registry::ArgRole::Body))
                            .collect()
                    },
                );
                let mut written_roles = Vec::new();
                for (argument, role) in roles {
                    let Some(super::InvocationWordOrigin::Written(written)) = argument
                        .checked_add(1)
                        .and_then(|ordinal| selected.words.origins().get(ordinal))
                    else {
                        continue;
                    };
                    let Some(argument) = written.checked_sub(1) else {
                        continue;
                    };
                    if !written_roles.contains(&(argument, role)) {
                        written_roles.push((argument, role));
                    }
                }
                written_roles
            }
        }
    }
    pub fn argument_literal(&self, argument: usize) -> Option<String> {
        match self {
            Self::Logical(selected) => selected.argument_literal(argument),
            Self::Authored(selected) => selected.argument_literal(argument),
            Self::Hosted(selected)
            | Self::NativeSource(selected)
            | Self::LogicalSource(selected) => {
                std::str::from_utf8(selected.words.arguments().get(argument)?.literal_bytes()?)
                    .ok()
                    .map(str::to_owned)
            }
        }
    }
    #[must_use]
    pub fn traits(&self) -> Option<tcl_registry::Traits> {
        match self {
            Self::Logical(selected) => Some(selected.traits()),
            Self::Authored(selected) => Some(selected.traits()),
            Self::Hosted(selected)
            | Self::NativeSource(selected)
            | Self::LogicalSource(selected) => selected
                .words
                .with_source_schema(selected.input.borrowed_context_registry(), |schema| {
                    schema.semantics.traits
                }),
        }
    }
    #[must_use]
    pub fn loop_bindings_conditional(&self) -> bool {
        match self {
            Self::Logical(selected) => selected.loop_bindings_conditional(),
            Self::Authored(selected) => selected.loop_bindings_conditional(),
            Self::Hosted(selected)
            | Self::NativeSource(selected)
            | Self::LogicalSource(selected) => selected
                .words
                .with_source_schema(selected.input.borrowed_context_registry(), |schema| {
                    schema.facts().repeated_args.iter().any(|layout| {
                        layout.conditional_binding
                            && layout.role == tcl_registry::ArgRole::LoopVarList
                    })
                })
                .unwrap_or(true),
        }
    }
    #[must_use]
    pub fn error_context(&self) -> Option<tcl_registry::InlineBodyErrorContext> {
        match self {
            Self::Logical(selected) => selected.error_context(),
            Self::Authored(selected) => selected.lowering_hook().and_then(|hook| {
                tcl_registry::SemanticOperationId::StructuredLowering(hook)
                    .inline_body_error_context()
            }),
            Self::Hosted(_) | Self::NativeSource(_) | Self::LogicalSource(_) => None,
        }
    }
}
