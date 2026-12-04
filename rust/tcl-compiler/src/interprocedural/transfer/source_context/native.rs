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

//! Original Native values and stores retain distinct ownership checks.

use super::{
    CommandTokens, InvocationMetadataContext, LexerConfig, Module, OriginalSummaryExpression,
    OriginalSummaryScript, Statement,
};
use tcl_binding::command_binding::ModuleInvocationSource;
use tcl_binding::command_binding::OriginalInvocationSourcePurpose;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::registry_invocation::{
    NormalTransferInvocation, ResolvedStatementInvocation,
    normal_transfer_invocation_with_metadata_context,
    resolved_tokens_invocation_with_metadata_context,
};
use tcl_lowering::ssa::SsaFunction;
use tcl_lowering::ssa::ValueKey;
use tcl_registry::facts::FactView;
use tcl_source::words::WordExpr;

macro_rules! n17_native_trace {
    ($($arg:tt)*) => {
        #[cfg(debug_assertions)]
        if tcl_dialect::trace_env::var("TCL_LSP_TRACE_N17_FOLD").as_deref() == Ok("first-gate-v1") {
            eprintln!("N17_NATIVE {}", format_args!($($arg)*));
        }
    };
}

fn n17_native_option<T>(stage: &str, value: Option<T>) -> Option<T> {
    if value.is_none() {
        n17_native_trace!("decline={stage}");
    }
    #[cfg(not(debug_assertions))]
    let _ = stage;
    value
}

fn n17_native_decline(stage: &str, value: bool) -> bool {
    if value {
        n17_native_trace!("decline={stage}");
    }
    #[cfg(not(debug_assertions))]
    let _ = stage;
    value
}

fn n17_native_outcome<T>(stage: &str, value: Option<T>) -> Option<T> {
    n17_native_trace!("stage={stage} present={}", value.is_some());
    #[cfg(not(debug_assertions))]
    let _ = stage;
    value
}

enum NativeTransferPurpose<'a> {
    ExecutionEntry,
    FreshSource(tcl_binding::command_binding::FreshNativeSourceAnalysis<'a>),
}

/// Why a nested command in value position was refused before its route ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NativeValueRefusal {
    /// A write role whose store does not land in the ordered state.
    StatefulNested,
    /// A read of a place nothing proves.
    NotExact,
    /// Anything else the gate refuses.
    Unsupported,
}

pub(in crate::interprocedural::transfer) struct NativeSummaryContext<'a> {
    module: &'a Module,
    registry: FactView<'a>,
    config: LexerConfig,
    purpose: NativeTransferPurpose<'a>,
}

impl<'a> NativeSummaryContext<'a> {
    pub(in crate::interprocedural::transfer) fn for_module(
        module: &'a Module,
        registry: FactView<'a>,
        config: LexerConfig,
    ) -> Option<Self> {
        n17_native_trace!(
            "factory.enter top={} bodies={}",
            module.top_level.statements.len(),
            module.body_units.len()
        );
        if n17_native_decline(
            "factory.config",
            config.normalized() != module.lexer_config.normalized(),
        ) || n17_native_decline("factory.dynamic-trace", module.has_dynamic_trace)
            || n17_native_decline(
                "factory.traced-commands",
                !module.traced_commands.is_empty(),
            )
            || n17_native_decline(
                "factory.retained-match",
                !n17_native_option(
                    "factory.retained",
                    module.facts.retained_source_bindings.as_ref(),
                )?
                .matches_module(module, registry),
            )
        {
            return None;
        }
        let purpose = match module.original_invocation_source_purpose(
            registry,
            n17_native_option(
                "factory.metadata",
                InvocationMetadataContext::for_module(registry, module),
            )?,
        ) {
            Some(OriginalInvocationSourcePurpose::Execution) => {
                NativeTransferPurpose::ExecutionEntry
            }
            None | Some(OriginalInvocationSourcePurpose::AuthoredSimulation) => {
                NativeTransferPurpose::FreshSource(n17_native_option(
                    "factory.fresh-projection",
                    n17_native_option(
                        "factory.fresh-retained",
                        module.facts.retained_source_bindings.as_ref(),
                    )?
                    .fresh_native_source_analysis(module, registry),
                )?)
            }
            _ => return n17_native_option("factory.other-purpose", None),
        };
        n17_native_trace!(
            "factory.accepted fresh={}",
            matches!(&purpose, NativeTransferPurpose::FreshSource(_))
        );
        Some(Self {
            module,
            registry,
            config,
            purpose,
        })
    }

    fn metadata<'w>(&'w self, tokens: &'w CommandTokens) -> Option<InvocationMetadataContext<'w>> {
        let retained = n17_native_option(
            "metadata.retained",
            self.module.facts.retained_source_bindings.as_ref(),
        )?;
        n17_native_option(
            "metadata.tokens-owner",
            retained.owns_original_tokens(tokens).then_some(()),
        )?;
        let origin = n17_native_option(
            "metadata.root-origin",
            n17_native_option(
                "metadata.positioned",
                retained.positioned_for_module(self.module, self.registry),
            )?
            .source_origin(),
        )?;
        let binding = n17_native_option("metadata.binding", tokens.source_binding())?;
        n17_native_option(
            "metadata.origin-Arc",
            std::sync::Arc::ptr_eq(
                origin,
                &n17_native_option("metadata.site", binding.invocation_site())?.source,
            )
            .then_some(()),
        )?;
        let metadata = n17_native_option(
            "metadata.for-module",
            binding.original_invocation_metadata_for_module(tokens, self.module, self.registry),
        )?;
        if let NativeTransferPurpose::FreshSource(source) = &self.purpose {
            n17_native_option(
                "metadata.fresh-attachment",
                source.matches_tokens(tokens, metadata).then_some(()),
            )?;
        }
        Some(metadata)
    }

    fn operation(
        &self,
        tokens: &CommandTokens,
    ) -> Option<(ResolvedStatementInvocation, NormalTransferInvocation)> {
        let metadata = n17_native_option("operation.metadata", self.metadata(tokens))?;
        Some((
            n17_native_option(
                "operation.strict",
                resolved_tokens_invocation_with_metadata_context(
                    self.registry,
                    Some(metadata),
                    tokens,
                ),
            )?,
            n17_native_option(
                "operation.normal",
                normal_transfer_invocation_with_metadata_context(
                    self.registry,
                    Some(metadata),
                    tokens,
                ),
            )?,
        ))
    }

    pub(in crate::interprocedural::transfer) fn with_store_operation<T>(
        &self,
        body: Option<tcl_binding::command_binding::ir::ProcedureId>,
        tokens: &CommandTokens,
        defs: &[(String, ValueKey)],
        ssa: &SsaFunction,
        apply: impl FnOnce(
            &ResolvedStatementInvocation,
            &tcl_registry::ResolvedInvocation<'_, '_>,
        ) -> Option<T>,
    ) -> Option<T> {
        n17_native_trace!("store.enter defs={} body={}", defs.len(), body.is_some());
        let (operation, normal) = n17_native_option("store.operation", self.operation(tokens))?;
        n17_native_option(
            "store.receiver",
            self.receiver(body, tokens, &normal, defs, ssa),
        )?;
        // A store whose value is a word (`set x [cmd]`) takes that word's
        // sole substitution; a keyed update (`dict unset d a`) has no stored
        // word and every word is literal.
        let stored = normal
            .stored_value_argument()
            .and_then(|index| index.checked_add(1));
        for (index, word) in operation.effective.words.iter().enumerate() {
            if Some(index) == stored {
                n17_native_option("store.sole-child", word.sole_command_substitution())?;
            } else if n17_native_decline(
                "store.nonliteral-argv",
                // A substituted word is admitted only as a whole scalar read
                // that no trace the module installs may name: the read runs
                // no code, and the consumer takes its value from the lattice
                // at this statement or abstains when the lattice has none.
                !(literal_word(word) || self.untraced_scalar_read(word)),
            ) {
                return None;
            }
        }
        let realm = n17_native_option(
            "store.realm",
            n17_native_option("store.binding", tokens.source_binding())?.invocation_realm(),
        )?;
        n17_native_outcome(
            "store.schema-or-consumer",
            operation.with_metadata_schema(
                self.registry,
                n17_native_option("store.schema-metadata", self.metadata(tokens))?,
                realm,
                |schema| apply(&operation, schema),
            ),
        )
    }

    /// Identity is proved before allowing the existing name-based place adapter.
    fn receiver(
        &self,
        body: Option<tcl_binding::command_binding::ir::ProcedureId>,
        tokens: &CommandTokens,
        normal: &NormalTransferInvocation,
        defs: &[(String, ValueKey)],
        ssa: &SsaFunction,
    ) -> Option<()> {
        use tcl_registry::native_compilation::VariableOperandBindingPhase;
        // Every written variable, at whichever arguments the command names
        // them: `set x [cmd]` at 0, `dict unset d a` at 1, after its
        // subcommand, `scan 12 %d%d a b` at 2 and 3.
        let roles = normal.variable_roles();
        if n17_native_decline(
            "receiver.phase-or-roles",
            roles.is_empty()
                || roles
                    .iter()
                    .any(|(_, role)| *role != tcl_registry::ArgRole::VarWrite)
                || normal.variable_binding_phase() != VariableOperandBindingPhase::AfterArguments,
        ) {
            return None;
        }
        if n17_native_decline("receiver.definitions", defs.is_empty()) {
            return None;
        }
        let binding = n17_native_option("receiver.binding", tokens.source_binding())?;
        // A stored word (`set x [cmd]`) is the sole substitution the value
        // comes from; a keyed update (`dict unset d a`) has none.
        if let Some(word) = normal.stored_value_word(&binding.variable_context, self.registry) {
            n17_native_option("receiver.stored-child", word.sole_command_substitution())?;
        }
        let mut proved = std::collections::HashSet::new();
        for (receiver, _) in &roles {
            let symbol = self.receiver_symbol(*receiver, normal, binding, defs, ssa)?;
            proved.insert(symbol);
        }
        // A repeated target (`regexp (a)(b) ab x x x`) is one definition.
        if n17_native_decline("receiver.every-definition", proved.len() != defs.len()) {
            return None;
        }
        let mut point = None;
        for (_, (symbol, version)) in defs {
            let name = ssa.var_name(*symbol).to_owned();
            for (&block, ssa_block) in &ssa.blocks {
                for (index, statement) in ssa_block.statements.iter().enumerate() {
                    if statement.defs.get(symbol) != Some(version) {
                        continue;
                    }
                    if n17_native_decline(
                        "receiver.current-point",
                        point.is_some_and(|owned| owned != (block, index))
                            || statement.defs.len() != defs.len()
                            || statement.may_defs.contains(symbol)
                            || statement.statement.tokens() != Some(tokens)
                            || self.statement_tokens(body, &statement.statement).as_ref()
                                != Some(tokens)
                            || ssa.var_symbol_at(block, index, &name) != Some(*symbol),
                    ) {
                        return None;
                    }
                    point = Some((block, index));
                }
            }
        }
        n17_native_option("receiver.owned-point", point.map(|_| ()))
    }

    /// The definition one written argument proves: a literal scalar name
    /// whose place, canonical key and SSA cell are the definition's own.
    fn receiver_symbol(
        &self,
        receiver: usize,
        normal: &NormalTransferInvocation,
        binding: &tcl_binding::command_binding::SourceInvocationBinding,
        defs: &[(String, ValueKey)],
        ssa: &SsaFunction,
    ) -> Option<tcl_lowering::ssa::Symbol> {
        let place = n17_native_option(
            "receiver.place",
            normal.variable_operand_place(receiver, &binding.variable_context, self.registry),
        )?;
        if n17_native_decline(
            "receiver.unbounded-place",
            place.observed
                || place.dynamic
                || place.index.is_some()
                || place.kind != tcl_names::place::PlaceKind::Scalar,
        ) {
            return None;
        }
        let key = n17_native_option(
            "receiver.canonical-key",
            tcl_binding::var_resolve::canonical_binding_value_key(&place),
        )?;
        let name = n17_native_option("receiver.literal-name", normal.argument_literal(receiver))?;
        let (display, (symbol, _)) = n17_native_option(
            "receiver.definition",
            defs.iter().find(|(display, _)| *display == name),
        )?;
        if n17_native_decline("receiver.SSA-cell-key", ssa.cell_key(*symbol) != Some(&key)) {
            return None;
        }
        if n17_native_decline(
            "receiver.name-projection",
            name != *display
                || ssa.var_name(*symbol) != name
                || ssa.var_symbol(&name) != Some(*symbol)
                || crate::naming::element_var_name(&name) != name,
        ) {
            return None;
        }
        Some(*symbol)
    }

    /// Whether a variable trace the module installs may be on `name`'s
    /// place: a computed trace target may be any place, and a literal one
    /// is compared by its array base's tail, which over-approximates.
    fn may_carry_variable_trace(&self, name: &str) -> bool {
        fn tail(name: &str) -> &str {
            tcl_syntax::naming::key_tail(crate::sccp::place_base(name))
        }
        self.module.has_dynamic_variable_trace
            || self
                .module
                .traced_variables
                .iter()
                .any(|traced| tail(traced) == tail(name))
    }

    /// A whole scalar read no trace may name: it runs no code, and the
    /// lattice reads its value at the statement (#2454).
    fn untraced_scalar_read(&self, word: &WordExpr) -> bool {
        let WordExpr::Variable { spelling, .. } = word else {
            return false;
        };
        tcl_syntax::naming::whole_scalar_variable_reference_name(spelling, self.config)
            .is_some_and(|name| !self.may_carry_variable_trace(name))
    }

    pub(in crate::interprocedural::transfer) fn with_value_operation<T>(
        &self,
        tokens: &CommandTokens,
        writes_land: bool,
        apply: impl FnOnce(
            &ResolvedStatementInvocation,
            &tcl_registry::ResolvedInvocation<'_, '_>,
        ) -> Option<T>,
    ) -> Option<T> {
        let (operation, normal) = n17_native_option("child.operation", self.operation(tokens))?;
        // An existence query reads no contents, but it does run the read
        // traces of the place it names, which may bind or unset it (tclsh
        // 8.4-9.1). Only a place no module trace may name answers from the
        // existence rung; any other keeps the variable-role refusal.
        let existence =
            tcl_binding::existence_query::operand(&operation.facts).is_some_and(|(_, argument)| {
                operation
                    .argument_literal(argument)
                    .is_some_and(|name| !self.may_carry_variable_trace(&name))
            });
        // A nested command whose only variable roles are reads of literal
        // names no module trace may name runs no code through them: the
        // consumer reads each place from the lattice or abstains. A write
        // role keeps the refusal unless the evaluation lands its stores in
        // its ordered state (`[incr x]` in an `expr` under local writes),
        // where the write's literal place is published as the read's is.
        let plain_reads = normal.variable_roles().iter().all(|&(argument, role)| {
            (role == tcl_registry::ArgRole::VarRead
                || (writes_land && role == tcl_registry::ArgRole::VarWrite))
                && operation
                    .argument_literal(argument)
                    .is_some_and(|name| !self.may_carry_variable_trace(&name))
        });
        if n17_native_decline(
            "child.roles-arguments-or-literals",
            (!existence && !plain_reads)
                || !tokens
                    .source_binding()?
                    .original_arguments_complete_normally(tokens)
                || !operation
                    .effective
                    .words
                    .iter()
                    .all(|word| literal_word(word) || self.untraced_scalar_read(word)),
        ) {
            return None;
        }
        let realm = tokens.source_binding()?.invocation_realm()?;
        n17_native_outcome(
            "child.schema-or-consumer",
            operation.with_metadata_schema(
                self.registry,
                n17_native_option("child.schema-metadata", self.metadata(tokens))?,
                realm,
                |schema| apply(&operation, schema),
            ),
        )
    }

    /// Why [`Self::with_value_operation`] refuses `tokens` in value position,
    /// or `None` where it admits the command: a variable role that reads
    /// (or reads before it writes) is a read nothing here proves; a write
    /// role that does not land is a store outside the ordered state;
    /// anything else is unsupported. The refusal runs no route.
    pub(in crate::interprocedural::transfer) fn value_refusal(
        &self,
        tokens: &CommandTokens,
        writes_land: bool,
    ) -> Option<NativeValueRefusal> {
        if self
            .with_value_operation(tokens, writes_land, |_, _| Some(()))
            .is_some()
        {
            return None;
        }
        let Some((_, normal)) = self.operation(tokens) else {
            return Some(NativeValueRefusal::Unsupported);
        };
        let roles = normal.variable_roles();
        let reads_before_write = normal
            .variable_traits()
            .contains(tcl_registry::Traits::READS_BEFORE_WRITE);
        let reads = roles.iter().any(|&(_, role)| {
            role == tcl_registry::ArgRole::VarRead
                || (reads_before_write && role == tcl_registry::ArgRole::VarWrite)
        });
        let writes = roles
            .iter()
            .any(|&(_, role)| role == tcl_registry::ArgRole::VarWrite);
        Some(if reads {
            NativeValueRefusal::NotExact
        } else if writes && !writes_land {
            NativeValueRefusal::StatefulNested
        } else {
            NativeValueRefusal::Unsupported
        })
    }

    pub(in crate::interprocedural::transfer) fn statement_tokens(
        &self,
        body: Option<tcl_binding::command_binding::ir::ProcedureId>,
        statement: &Statement,
    ) -> Option<CommandTokens> {
        let script = match body {
            Some(body) => {
                n17_native_option(
                    "statement.body-owner",
                    self.module.procedure_ids.owns(body).then_some(()),
                )?;
                if let Some(procedure) = self.module.body_units.get(&body) {
                    n17_native_option(
                        "statement.card-match",
                        n17_native_option(
                            "statement.card",
                            self.module
                                .facts
                                .original_native_declaration_body_units
                                .get(&body),
                        )?
                        .matches_procedure(self.module, procedure)
                        .then_some(()),
                    )?;
                    &procedure.body
                } else {
                    // An installed declaration's body: each statement below
                    // still proves its own original tokens and metadata.
                    &n17_native_option("statement.body", self.module.procedures.get(&body))?.body
                }
            }
            None => &self.module.top_level,
        };
        let mut selected: Option<CommandTokens> = None;
        for original in &script.statements {
            if original.span() != statement.span() {
                continue;
            }
            let tokens = n17_native_option(
                "statement.tokens",
                script.retained_source_tokens_for_statement(original),
            )?;
            n17_native_option("statement.metadata", self.metadata(tokens))?;
            if statement
                .tokens()
                .is_some_and(|supplied| supplied != tokens)
                || selected.as_ref().is_some_and(|prior| prior != tokens)
            {
                return None;
            }
            selected = Some(tokens.clone());
        }
        n17_native_option("statement.selected", selected)
    }

    /// The original producer of a parsed expression, as the source context
    /// selects it: the one written operand whose expression advice matches.
    pub(in crate::interprocedural::transfer) fn expression(
        &self,
        parent: &CommandTokens,
        expression: &crate::expr_ast::ExprNode,
        base: Option<u32>,
    ) -> Option<OriginalSummaryExpression> {
        n17_native_option("expression.parent-metadata", self.metadata(parent))?;
        let mut pending = vec![parent.clone()];
        let mut selected: Option<OriginalSummaryExpression> = None;
        while let Some(tokens) = pending.pop() {
            n17_native_option("expression.metadata", self.metadata(&tokens))?;
            for written in 1..tokens.words().len() {
                let Some(advice) =
                    tcl_binding::registry_invocation::original_expression_operand_advice_for_word(
                        self.registry,
                        &tokens,
                        written,
                    )
                else {
                    continue;
                };
                if advice.expression != *expression
                    || base.is_some_and(|base| base != advice.expression_base)
                {
                    continue;
                }
                let next = OriginalSummaryExpression {
                    parent: tokens.clone(),
                    base: advice.expression_base,
                };
                if selected.as_ref().is_some_and(|previous| {
                    previous.base != next.base || previous.parent != next.parent
                }) {
                    return None;
                }
                selected = Some(next);
            }
            if base.is_some() {
                pending.extend(self.children(&tokens)?);
            }
        }
        n17_native_option("expression.selected", selected)
    }

    pub(in crate::interprocedural::transfer) fn expression_substitution(
        &self,
        expression: &OriginalSummaryExpression,
        script: &str,
        start: u32,
        end: u32,
    ) -> Option<OriginalSummaryScript> {
        let site = tcl_source::words::SourceSite::source(tcl_lexer::Span::new(
            expression.base.checked_add(start)?,
            expression.base.checked_add(end)?.checked_add(1)?,
        ));
        self.substitution(&expression.parent, &site, script)
    }

    fn children(&self, tokens: &CommandTokens) -> Option<Vec<CommandTokens>> {
        tcl_binding::word_subst::checked_original_lifted_calls_with_metadata_context(
            tokens,
            self.config.nested(),
            self.registry,
            self.metadata(tokens)?,
        )?
        .into_iter()
        .map(|call| {
            let child = call.tokens?;
            self.metadata(&child)?;
            Some(child)
        })
        .collect()
    }

    pub(in crate::interprocedural::transfer) fn substitution(
        &self,
        parent: &CommandTokens,
        site: &tcl_source::words::SourceSite,
        script: &str,
    ) -> Option<OriginalSummaryScript> {
        let metadata = n17_native_option("substitution.parent-metadata", self.metadata(parent))?;
        if n17_native_decline(
            "substitution.provenance",
            site.provenance != tcl_source::words::Provenance::Source,
        ) {
            return None;
        }
        let origin = &parent.source_binding()?.invocation_site()?.source;
        let spelling = origin
            .source_image()
            .try_text()
            .ok()?
            .get(site.span.as_range())?;
        if spelling.strip_prefix('[')?.strip_suffix(']')? != script {
            return None;
        }
        let calls = n17_native_option(
            "substitution.inventory",
            tcl_binding::word_subst::checked_original_lifted_calls_with_metadata_context(
                parent,
                self.config.nested(),
                self.registry,
                metadata,
            ),
        )?;
        let mut selected = calls.into_iter().filter(|call| call.span == site.span);
        let call = n17_native_option("substitution.selected-child", selected.next())?;
        if selected.next().is_some() {
            return None;
        }
        let child = n17_native_option("substitution.child-tokens", call.tokens)?;
        n17_native_option("substitution.child-metadata", self.metadata(&child))?;
        std::sync::Arc::ptr_eq(origin, &child.source_binding()?.invocation_site()?.source)
            .then_some(())?;
        Some(OriginalSummaryScript {
            text: script.to_owned(),
            base: site.span.start().checked_add(1)?,
            commands: vec![child],
        })
    }
}

fn literal_word(word: &WordExpr) -> bool {
    match word {
        WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. } => true,
        WordExpr::Template { parts, .. } => parts
            .iter()
            .all(|part| matches!(part, tcl_source::words::WordPart::Text { .. })),
        _ => false,
    }
}
