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

//! Template-word plans and case-list selections a caller asks for over words whose values it already holds.

use super::super::argument_words::{OperandSource, plan_clause_count, switch_arguments};
use tcl_binding::command_binding::ir::Statement;
use tcl_lexer::LexerConfig;
use tcl_registry::facts::FactView;
use tcl_registry::value_transfer::{
    Budget, FactDomain, OperandId, PlanAnswer, SelectionFact, TransferAnswer,
};
use tcl_registry::{InvocationWord, InvocationWords};
use tcl_syntax::word_rules::WordValueRules;

/// How one word of a case-list call was written, for a consumer that reads
/// the call's words rather than the lattice ([`literal_selection`]). The
/// releases part on a fall-through body's delimiters, so a word whose value
/// the caller proves says how it was spelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WordForm {
    /// A bare word with nothing to substitute.
    Bare,
    /// A double-quoted word with nothing to substitute.
    Quoted,
    /// A brace-quoted word.
    Braced,
    /// A word whose value the caller does not prove.
    Unproven,
}

/// The selection a case-list call makes over words whose values the caller
/// proves, with what its indices read against.
#[derive(Debug, Clone)]
pub(crate) struct LiteralSelection {
    /// The selection: one entry, for the one subject value the words state.
    pub fact: SelectionFact,
    /// The plan's subject word, an index into the call's words.
    pub subject: usize,
    /// How many pattern and body pairs the plan read.
    pub clauses: usize,
}

/// The inputs over `words` for the resolved case-list command `command`:
/// every word exact but the unproven ones, each with the structure its form
/// states.
fn literal_selection_inputs<'a>(
    command: &'a str,
    words: &[(&'a str, WordForm)],
    profile: Option<&'static tcl_dialect::DialectProfile>,
) -> tcl_registry::value_transfer::LiteralInputs<'a> {
    let texts: Vec<&str> = words.iter().map(|&(text, _)| text).collect();
    let mut inputs =
        tcl_registry::value_transfer::LiteralInputs::new(command, None, &texts, profile);
    for (index, &(_, form)) in words.iter().enumerate() {
        let id = OperandId(index);
        inputs = match form {
            WordForm::Bare => inputs.with_bare(id),
            WordForm::Quoted => inputs.with_quoted(id),
            WordForm::Braced => inputs.with_braced(id),
            WordForm::Unproven => inputs.with_unproven(id),
        };
    }
    inputs
}

/// The selection the case-list call `head words…` makes when the caller
/// proves the words' values (`docs/design/compiler/value-transfers.md`
/// § *`switch`*): the registry's declared `Selection` transfer for the
/// resolved command, the shared core choosing the arm. `subject` gives the
/// plan's subject word the value the caller proves for it when the words
/// spell it otherwise (`$mode`). `None` where the head declares no
/// selection, or the plan or the transfer declines.
pub(crate) fn literal_selection(
    registry: FactView<'_>,
    head: &str,
    words: &[(&str, WordForm)],
    subject: Option<&str>,
) -> Option<LiteralSelection> {
    let invocation: Vec<InvocationWord<'_>> = words
        .iter()
        .map(|&(text, form)| match form {
            WordForm::Unproven => InvocationWord::Dynamic,
            _ => InvocationWord::Literal(text),
        })
        .collect();
    let resolved = registry
        .resolve_structured_invocation(
            InvocationWords::structured(InvocationWord::Literal(head), &invocation),
            registry.own_surface_query(),
        )
        .resolved()?;
    let semantics = resolved.semantics.value.semantics()?;
    let command = resolved.canonical_command;
    let profile = registry.profile();
    let mut inputs = literal_selection_inputs(command, words, profile);
    let mut plan = semantics.structure(&inputs);
    if let (Some(value), PlanAnswer::CaseList { subject: at, .. }) = (subject, &plan) {
        let mut proven = words.to_vec();
        *proven.get_mut(at.0)? = (value, WordForm::Bare);
        inputs = literal_selection_inputs(command, &proven, profile);
        plan = semantics.structure(&inputs);
    }
    let PlanAnswer::CaseList {
        subject: at, arms, ..
    } = plan
    else {
        return None;
    };
    let clauses = plan_clause_count(
        &inputs,
        &arms,
        WordValueRules::from_config(&LexerConfig::for_profile(profile)),
    )?;
    let TransferAnswer::Selection(fact) =
        semantics.transfer(FactDomain::Selection, &inputs, &mut Budget::evaluation())
    else {
        return None;
    };
    Some(LiteralSelection {
        fact,
        subject: at.0,
        clauses,
    })
}

/// The form a lowered word's source says it has.
const fn form_of(source: OperandSource) -> WordForm {
    match source {
        OperandSource::Literal => WordForm::Bare,
        OperandSource::QuotedLiteral => WordForm::Quoted,
        OperandSource::BracedLiteral => WordForm::Braced,
        OperandSource::Substituted | OperandSource::Unknown => WordForm::Unproven,
    }
}

/// The selection the lowered case-list statement `stmt` makes when its
/// subject word holds `subject`: the words as the lowering recorded them
/// (`switch_arguments` over `raw_args` and the delimiter flags), through
/// [`literal_selection`] for the command the statement names. Only where the
/// plan reads the statement's own subject and clause count — an inliner
/// renames `subject` and leaves `raw_args` — and where the words'
/// delimiters were recorded; `None` otherwise.
pub(crate) fn statement_selection(
    registry: FactView<'_>,
    stmt: &Statement,
    subject: &str,
) -> Option<SelectionFact> {
    let Statement::Switch {
        subject: written,
        arms,
        default_body,
        raw_args,
        raw_arg_braced,
        raw_arg_quoted,
        command,
        ..
    } = stmt
    else {
        return None;
    };
    if raw_arg_braced.len() != raw_args.len() || raw_arg_quoted.len() != raw_args.len() {
        return None;
    }
    let config = LexerConfig::for_profile(registry.profile());
    let cooked = switch_arguments(raw_args, (raw_arg_braced, raw_arg_quoted), &config);
    let words: Vec<(&str, WordForm)> = cooked
        .iter()
        .map(|word| (word.text.as_ref(), form_of(word.source)))
        .collect();
    let selection = literal_selection(registry, command, &words, Some(subject))?;
    let clauses = arms.len() + usize::from(default_body.is_some());
    (raw_args.get(selection.subject) == Some(written) && selection.clauses == clauses)
        .then_some(selection.fact)
}
