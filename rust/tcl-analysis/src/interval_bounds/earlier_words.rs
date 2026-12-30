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

//! Index accesses after an earlier word of the same command wrote the index or
//! the list (#3171).
//!
//! In `list [set i 5] [lindex $l $i]` both substitutions belong to one
//! statement, so the SSA form has one version of `i` for what the words leave
//! and no value for it. Where the values before the statement are constants,
//! running the words in order gives it.

use std::collections::HashMap;

use tcl_binding::command_binding::ir::CommandTokens;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::registry_invocation::invocation_word;
use tcl_binding::word_subst::{LiftedCall, lifted_calls, lifted_calls_in_template};
use tcl_names::command::BindingKind;
use tcl_registry::value_transfer::{
    Budget, EvalAnswer, ExactValue, LiteralInputs, OperandId, StoreOutcome,
};
use tcl_registry::{ArgRole, IntrinsicId, SemanticOperationId, Traits};
use tcl_source::words::WordExpr;
use tcl_values::lattice::const_string_forms;

use super::{
    BoundsCtx, BoundsFinding, CandidateSite, LINDEX, SsaSourceView, Symbol, classify,
    literal_list_length, reaching_versions,
};
use crate::intervals;
use tcl_core_types::DiagCode;

/// What each variable a word wrote holds, `None` where that is not known.
type Written = HashMap<Symbol, Option<String>>;

/// Whether `call`, a substitution of the command `outer`, runs the builtin its
/// name spells.
fn runs_a_builtin(call: &LiftedCall, outer: Option<&CommandTokens>) -> bool {
    let own = call
        .tokens
        .as_ref()
        .and_then(|tokens| tokens.source_binding());
    let looked_up;
    let binding = if let Some(binding) = own {
        binding
    } else {
        let Some(outer) = outer.and_then(|tokens| tokens.source_binding()) else {
            return false;
        };
        looked_up = outer.lookup_command_word(&call.command);
        &looked_up
    };
    !binding.unknown
        && !binding.may_be_absent
        && !binding.targets.is_empty()
        && binding
            .targets
            .iter()
            .all(|target| target.registry_backed && target.kind == BindingKind::Builtin)
}

impl<T: std::hash::BuildHasher> BoundsCtx<'_, T> {
    /// Checks the list reads among the words at `site`.
    pub(super) fn process_earlier_words(
        &self,
        site: &CandidateSite<'_>,
        findings: &mut Vec<BoundsFinding>,
    ) {
        let config = tcl_lexer::LexerConfig::from_grammar(self.grammar);
        let statement = &site.block_stmts[site.stmt_idx].statement;
        let view = SsaSourceView::at_statement(self.ssa, site.bn, site.stmt_idx);
        let tokens = view.source_tokens().or_else(|| statement.tokens());
        let mut calls = lifted_calls(tokens, config);
        let template = tokens.and_then(|tokens| self.template_of(tokens.words()));
        if let Some(text) = &template {
            calls.extend(lifted_calls_in_template(text, config));
        }
        if calls.len() < 2 && template.is_none() {
            return;
        }
        let mut written = Written::new();
        for call in &calls {
            if !runs_a_builtin(call, tokens) {
                return;
            }
            if let Some(finding) = self.checked_read(call, site, &written, template.is_some())
                && !findings.iter().any(|seen| {
                    seen.span == finding.span
                        && seen.code == finding.code
                        && seen.index_var == finding.index_var
                })
            {
                findings.push(finding);
            }
            if !self.run(call, site, &mut written) {
                return;
            }
        }
    }

    /// The text a command of these words substitutes: its only argument, in
    /// braces.
    fn template_of(&self, words: &[WordExpr]) -> Option<String> {
        let [head, text] = words else {
            return None;
        };
        let head = invocation_word(head).literal()?.to_owned();
        let text = invocation_word(text).literal()?.to_owned();
        self.semantics
            .registry
            .call_traits(&head, &[&text])
            .contains(Traits::PERFORMS_SUBSTITUTION)
            .then_some(text)
    }

    /// The finding for `call`, where it reads a list out of its range and a
    /// word before it wrote what it reads, or it is in a template.
    fn checked_read(
        &self,
        call: &LiftedCall,
        site: &CandidateSite<'_>,
        written: &Written,
        in_template: bool,
    ) -> Option<BoundsFinding> {
        let registry = self.semantics.registry;
        let args: Vec<&str> = call.args.iter().map(String::as_str).collect();
        let operation = registry
            .resolve_invocation(&call.command, &args, registry.own_surface_query())?
            .facts()
            .operation;
        let [list, index] = call.arg_words.as_slice() else {
            return None;
        };
        if operation != SemanticOperationId::Intrinsic(IntrinsicId::ListIndex) {
            return None;
        }
        let index_var = self.variable(index)?;
        let view = site.source_view(self.ssa);
        let rewritten = |name: &String| {
            view.symbol(name)
                .is_some_and(|symbol| written.contains_key(&symbol))
        };
        if !in_template
            && !rewritten(&index_var)
            && !self.variable(list).as_ref().is_some_and(rewritten)
        {
            return None;
        }
        let rules = tcl_syntax::word_rules::WordValueRules::from_grammar(&self.grammar);
        let length = literal_list_length(&self.value(list, site, written)?, rules)?;
        let index = tcl_cmd_core::index::resolve_opt_with(
            &self.value(index, site, written)?,
            usize::try_from(length).ok()?,
            self.numbers,
        )?;
        let interval = intervals::constant(index);
        let reason = classify(interval, length, false, None, None)?;
        Some(BoundsFinding {
            span: site.span,
            code: DiagCode::W230,
            command: LINDEX.to_owned(),
            index_var,
            index_interval: interval,
            length,
            reason: reason.to_owned(),
        })
    }

    /// Records what `call` writes. False where it may write what its words do
    /// not show.
    fn run(&self, call: &LiftedCall, site: &CandidateSite<'_>, written: &mut Written) -> bool {
        let registry = self.semantics.registry;
        let args: Vec<&str> = call.args.iter().map(String::as_str).collect();
        let head = call.command.as_str();
        let Some(invocation) =
            registry.resolve_invocation(head, &args, registry.own_surface_query())
        else {
            return false;
        };
        let traits = registry.call_traits(head, &args);
        if traits.intersects(
            tcl_registry::FRAME_REACH_TRAITS
                | Traits::PERFORMS_SUBSTITUTION
                | Traits::CREATES_SCOPE_ALIAS,
        ) || registry.frame_effect(head).is_some()
            || !registry
                .arg_indices_for_role(head, &args, ArgRole::Body)
                .is_empty()
        {
            return false;
        }
        if invocation
            .facts()
            .state_transitions
            .declared()
            .is_some_and(tcl_registry::StateTransitions::touches_command_bindings)
        {
            return false;
        }
        let targets = registry.arg_indices_for_role(head, &args, ArgRole::VarWrite);
        // A name without a symbol of its own may be a link to another one.
        let symbols: Option<Vec<Symbol>> = targets
            .iter()
            .map(|&target| {
                let name = self.value(call.arg_words.get(target)?, site, written)?;
                site.source_view(self.ssa).symbol(&name)
            })
            .collect();
        let Some(symbols) = symbols else {
            return false;
        };
        let values: Option<Vec<String>> = call
            .arg_words
            .iter()
            .map(|word| self.value(word, site, written))
            .collect();
        let outcomes = values.map(|values| {
            let texts: Vec<&str> = values.iter().map(String::as_str).collect();
            let mut inputs = LiteralInputs::new(head, None, &texts, registry.profile());
            for &target in &targets {
                inputs = inputs.with_role(OperandId(target), ArgRole::VarWrite);
                if let Some(name) = texts.get(target)
                    && let Some(prior) = self.current(name, site, written)
                {
                    inputs = inputs.with_prior(name, ExactValue::text(&prior));
                }
            }
            match invocation
                .semantics
                .value
                .semantics()
                .map(|semantics| semantics.evaluate(&inputs, &mut Budget::evaluation()))
            {
                Some(EvalAnswer::Evaluated(outcome)) => outcome.ordered_stores,
                _ => Vec::new(),
            }
        });
        for (target, symbol) in targets.into_iter().zip(symbols) {
            let stored = outcomes.iter().flatten().find_map(|store| match store {
                StoreOutcome::Write { target: at, value } if at.0.0 == target => {
                    String::from_utf8(value.bytes.clone()).ok()
                }
                _ => None,
            });
            written.insert(symbol, stored);
        }
        true
    }

    fn variable(&self, word: &WordExpr) -> Option<String> {
        let (spelling, _) = word.sole_variable_substitution()?;
        tcl_syntax::naming::whole_scalar_variable_reference_name(
            spelling,
            tcl_lexer::LexerConfig::from_grammar(self.grammar),
        )
        .map(String::from)
    }

    fn value(
        &self,
        word: &WordExpr,
        site: &CandidateSite<'_>,
        written: &Written,
    ) -> Option<String> {
        match self.variable(word) {
            Some(name) => self.current(&name, site, written),
            None => invocation_word(word).literal().map(ToOwned::to_owned),
        }
    }

    /// What `name` holds once the words walked so far have run.
    fn current(&self, name: &str, site: &CandidateSite<'_>, written: &Written) -> Option<String> {
        let symbol = site.source_view(self.ssa).symbol(name)?;
        if let Some(value) = written.get(&symbol) {
            return value.clone();
        }
        let reaching = reaching_versions(site.entry_versions, site.block_stmts, site.stmt_idx);
        let constant = self.sccp.values.get(&(symbol, *reaching.get(&symbol)?))?;
        match const_string_forms(constant)?.as_slice() {
            [value] => Some(value.to_string()),
            _ => None,
        }
    }
}
